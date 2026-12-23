use super::{TenantTokenCache, im};
use crate::{ChannelError, Result, vault::ChannelVault};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use workshop_core::{ActorKind, CapabilityScope, CredentialHandle, HostRole};
use zeroize::Zeroizing;

const DEFAULT_API_BASE: &str = "https://open.feishu.cn";
const JSON_LIMIT: usize = 2 * 1024 * 1024;
const MAX_BATCH_IDS: usize = 50;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ImReadQuery {
    ListMessages {
        container_id_type: String,
        container_id: String,
        start_time: Option<String>,
        end_time: Option<String>,
        page_size: Option<u32>,
        page_token: Option<String>,
    },
    GetMessage {
        message_id: String,
    },
    BatchGetMessages {
        message_ids: Vec<String>,
        #[serde(default)]
        user_id_type: Option<String>,
    },
    SearchMessages {
        query: String,
        #[serde(default)]
        chat_id: Option<String>,
        #[serde(default)]
        sender_id: Option<String>,
        #[serde(default)]
        start_time: Option<String>,
        #[serde(default)]
        end_time: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    ListThreads {
        container_id: String,
        #[serde(default)]
        start_time: Option<String>,
        #[serde(default)]
        end_time: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    ListChats {
        page_size: Option<u32>,
        page_token: Option<String>,
    },
    SearchChats {
        query: String,
        #[serde(default)]
        user_id_type: Option<String>,
        #[serde(default)]
        page_size: Option<u32>,
        #[serde(default)]
        page_token: Option<String>,
    },
    GetChat {
        chat_id: String,
    },
    ListChatMembers {
        chat_id: String,
        #[serde(default)]
        member_id_type: Option<String>,
        page_size: Option<u32>,
        page_token: Option<String>,
    },
    GetUser {
        open_id: String,
        #[serde(default)]
        user_id_type: Option<String>,
    },
    DownloadResource {
        message_id: String,
        file_key: String,
        resource_type: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImReadCommand {
    pub credential: CredentialHandle,
    #[serde(default)]
    pub api_base: Option<String>,
    pub query: ImReadQuery,
}

#[derive(Clone)]
pub struct ImReader {
    vault: ChannelVault,
    tokens: TenantTokenCache,
}

impl ImReader {
    pub fn new(vault: ChannelVault, tokens: TenantTokenCache) -> Self {
        Self { vault, tokens }
    }
    pub async fn execute(&self, command: &ImReadCommand) -> Result<Value> {
        let base = command
            .api_base
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/');
        let token = self.resolve_token(base, &command.credential).await?;
        let http = self.tokens.http();
        let q = &command.query;
        match q {
            ImReadQuery::DownloadResource {
                message_id: mid,
                file_key: fk,
                resource_type: rt,
            } => self.download(http, base, &token, mid, fk, rt).await,
            ImReadQuery::SearchMessages { .. } => self.search_messages(http, base, &token, q).await,
            ImReadQuery::BatchGetMessages { .. } => {
                let (url, params) = query_url(base, q)?;
                let response = json_response(http, &url, &token, &params).await?;
                let bytes = bounded_bytes(response, JSON_LIMIT).await?;
                let mut payload = parse_json(&bytes)?;
                self.enrich_senders(http, base, &token, &mut payload).await;
                Ok(payload)
            }
            query => {
                let (url, params) = query_url(base, query)?;
                let response = json_response(http, &url, &token, &params).await?;
                let bytes = bounded_bytes(response, JSON_LIMIT).await?;
                parse_json(&bytes)
            }
        }
    }

    async fn resolve_token(
        &self,
        base: &str,
        handle: &CredentialHandle,
    ) -> Result<Zeroizing<String>> {
        if handle.actor == ActorKind::User {
            let role = HostRole::Delivery;
            let scope = CapabilityScope::UserRead;
            let secret = self.vault.resolve_user(role, handle, scope)?;
            return Ok(Zeroizing::new(secret.access_token.clone()));
        }
        let secret =
            self.vault
                .resolve_bot(HostRole::Delivery, handle, CapabilityScope::Delivery)?;
        let token = self
            .tokens
            .get_or_refresh(handle.channel_id, handle.generation, base, &secret)
            .await?;
        Ok(token)
    }

    async fn download(
        &self,
        http: &reqwest::Client,
        base: &str,
        token: &str,
        message_id: &str,
        file_key: &str,
        resource_type: &str,
    ) -> Result<Value> {
        validate_id(message_id, "message_id")?;
        validate_id(file_key, "file_key")?;
        validate_resource_type(resource_type)?;
        let url = resource_url(base, message_id, file_key);
        let response = resource_response(http, &url, token, resource_type).await?;
        let bytes = bounded_bytes(response, im::MAX_RESOURCE_BYTES).await?;
        let hash = im::verify_download_bytes(&bytes, None)?;
        Ok(json!({
            "content_type": "application/octet-stream",
            "byte_len": bytes.len(),
            "sha256": hash,
            "data_base64": B64.encode(bytes),
        }))
    }

    async fn search_messages(
        &self,
        http: &reqwest::Client,
        base: &str,
        token: &str,
        query: &ImReadQuery,
    ) -> Result<Value> {
        let (url, params, body) = search_request(base, query)?;
        let response = http
            .post(url)
            .bearer_auth(token)
            .query(&params)
            .json(&body)
            .send()
            .await?;
        let bytes = bounded_bytes(response, JSON_LIMIT).await?;
        parse_json(&bytes)
    }

    async fn enrich_senders(
        &self,
        http: &reqwest::Client,
        base: &str,
        token: &str,
        payload: &mut Value,
    ) {
        let chats = im::missing_sender_chats(payload);
        if chats.is_empty() {
            return;
        }
        let mut names = HashMap::new();
        for chat_id in chats {
            let url = format!("{base}/open-apis/im/v1/chats/{chat_id}/members");
            let params = [("member_id_type", "open_id"), ("page_size", "100")];
            let Ok(resp) = http.get(url).bearer_auth(token).query(&params).send().await else {
                continue;
            };
            let Ok(bytes) = bounded_bytes(resp, JSON_LIMIT).await else {
                continue;
            };
            if let Ok(parsed) = parse_json(&bytes) {
                names.extend(im::extract_member_names(&parsed));
            }
        }
        im::apply_sender_names(payload, &names);
    }
}

fn search_request(
    base: &str,
    query: &ImReadQuery,
) -> Result<(String, Vec<(&'static str, String)>, Value)> {
    let ImReadQuery::SearchMessages {
        query: text,
        chat_id,
        sender_id,
        start_time,
        end_time,
        page_size: size,
        page_token,
    } = query
    else {
        return Err(ChannelError::Protocol("invalid search query".into()));
    };
    let mut params = vec![("page_size", page_size(*size))];
    if let Some(v) = page_token {
        params.push(("page_token", v.clone()));
    }
    let body = im::parse_search_body(
        text,
        chat_id.as_deref(),
        sender_id.as_deref(),
        start_time.as_deref(),
        end_time.as_deref(),
    )?;
    Ok((format!("{base}/open-apis/search/v2/message"), params, body))
}

fn parse_json(bytes: &[u8]) -> Result<serde_json::Value> {
    serde_json::from_slice(bytes)
        .map_err(|_| ChannelError::Protocol("invalid JSON response".into()))
}
async fn json_response(
    http: &reqwest::Client,
    url: &str,
    token: &str,
    params: &[(&str, String)],
) -> Result<reqwest::Response> {
    Ok(http
        .get(url)
        .bearer_auth(token)
        .query(params)
        .send()
        .await?)
}
async fn resource_response(
    http: &reqwest::Client,
    url: &str,
    token: &str,
    resource_type: &str,
) -> Result<reqwest::Response> {
    Ok(http
        .get(url)
        .bearer_auth(token)
        .query(&[("type", resource_type)])
        .send()
        .await?)
}
fn validate_container(value: &str) -> Result<()> {
    if matches!(value, "chat" | "thread") {
        return Ok(());
    }
    Err(ChannelError::Protocol(
        "container_id_type must be chat or thread".into(),
    ))
}
fn resource_url(base: &str, message_id: &str, file_key: &str) -> String {
    format!("{base}/open-apis/im/v1/messages/{message_id}/resources/{file_key}")
}
fn validate_resource_type(value: &str) -> Result<()> {
    if matches!(value, "image" | "file") {
        Ok(())
    } else {
        Err(ChannelError::Protocol(
            "resource_type must be image or file".into(),
        ))
    }
}
fn page_size(value: Option<u32>) -> String {
    value.unwrap_or(50).clamp(1, 50).to_string()
}
use im::validate_id;
fn member_page_size(value: Option<u32>) -> String {
    value.unwrap_or(100).clamp(1, 100).to_string()
}
fn id_type(value: Option<&str>) -> Result<String> {
    let raw = value.unwrap_or("open_id");
    if matches!(raw, "open_id" | "union_id" | "user_id") {
        return Ok(raw.to_string());
    }
    Err(ChannelError::Protocol(format!("invalid id_type: {raw}")))
}
fn query_url(base: &str, query: &ImReadQuery) -> Result<(String, Vec<(&'static str, String)>)> {
    match query {
        ImReadQuery::ListMessages {
            container_id_type,
            container_id,
            start_time,
            end_time,
            page_size: size,
            page_token,
        } => {
            validate_container(container_id_type)?;
            let mut p = vec![
                ("container_id_type", container_id_type.clone()),
                ("container_id", container_id.clone()),
                ("page_size", page_size(*size)),
            ];
            if let Some(v) = start_time {
                p.push(("start_time", v.clone()));
            }
            if let Some(v) = end_time {
                p.push(("end_time", v.clone()));
            }
            if let Some(v) = page_token {
                p.push(("page_token", v.clone()));
            }
            Ok((format!("{base}/open-apis/im/v1/messages"), p))
        }
        ImReadQuery::GetMessage { message_id } => {
            validate_id(message_id, "message_id")?;
            Ok((
                format!("{base}/open-apis/im/v1/messages/{message_id}"),
                vec![],
            ))
        }
        ImReadQuery::BatchGetMessages {
            message_ids,
            user_id_type,
        } => batch_get_url(base, message_ids, user_id_type.as_deref()),
        ImReadQuery::ListThreads {
            container_id,
            start_time,
            end_time,
            page_size: size,
            page_token,
        } => {
            validate_id(container_id, "container_id")?;
            let mut p = vec![
                ("container_id_type", "thread".to_string()),
                ("container_id", container_id.clone()),
                ("page_size", page_size(*size)),
            ];
            if let Some(v) = start_time {
                p.push(("start_time", v.clone()));
            }
            if let Some(v) = end_time {
                p.push(("end_time", v.clone()));
            }
            if let Some(v) = page_token {
                p.push(("page_token", v.clone()));
            }
            Ok((format!("{base}/open-apis/im/v1/messages"), p))
        }
        ImReadQuery::ListChats {
            page_size: size,
            page_token,
        } => {
            let mut p = vec![("page_size", page_size(*size))];
            if let Some(v) = page_token {
                p.push(("page_token", v.clone()));
            }
            Ok((format!("{base}/open-apis/im/v1/chats"), p))
        }
        ImReadQuery::SearchChats {
            query,
            user_id_type,
            page_size: size,
            page_token,
        } => {
            if query.trim().is_empty() {
                return Err(ChannelError::Protocol("search query required".into()));
            }
            let mut p = vec![
                ("query", query.trim().to_string()),
                ("page_size", page_size(*size)),
            ];
            if user_id_type.is_some() {
                p.push(("user_id_type", id_type(user_id_type.as_deref())?));
            }
            if let Some(v) = page_token {
                p.push(("page_token", v.clone()));
            }
            Ok((format!("{base}/open-apis/im/v1/chats/search"), p))
        }
        ImReadQuery::GetChat { chat_id } => {
            validate_id(chat_id, "chat_id")?;
            Ok((format!("{base}/open-apis/im/v1/chats/{chat_id}"), vec![]))
        }
        ImReadQuery::ListChatMembers {
            chat_id,
            member_id_type,
            page_size: size,
            page_token,
        } => {
            validate_id(chat_id, "chat_id")?;
            let mut p = vec![
                ("member_id_type", id_type(member_id_type.as_deref())?),
                ("page_size", member_page_size(*size)),
            ];
            if let Some(v) = page_token {
                p.push(("page_token", v.clone()));
            }
            Ok((format!("{base}/open-apis/im/v1/chats/{chat_id}/members"), p))
        }
        ImReadQuery::GetUser {
            open_id,
            user_id_type,
        } => {
            validate_id(open_id, "open_id")?;
            let p = vec![("user_id_type", id_type(user_id_type.as_deref())?)];
            Ok((format!("{base}/open-apis/contact/v3/users/{open_id}"), p))
        }
        ImReadQuery::DownloadResource { .. } | ImReadQuery::SearchMessages { .. } => {
            Err(ChannelError::Protocol("invalid read query".into()))
        }
    }
}
fn batch_get_url(
    base: &str,
    message_ids: &[String],
    user_id_type: Option<&str>,
) -> Result<(String, Vec<(&'static str, String)>)> {
    if message_ids.is_empty() || message_ids.len() > MAX_BATCH_IDS {
        return Err(ChannelError::Protocol(
            "message_ids must contain 1..=50 entries".into(),
        ));
    }
    let mut p = Vec::with_capacity(message_ids.len() + 1);
    for mid in message_ids {
        validate_id(mid, "message_id")?;
        p.push(("message_ids", mid.clone()));
    }
    if user_id_type.is_some() {
        p.push(("user_id_type", id_type(user_id_type)?));
    }
    Ok((format!("{base}/open-apis/im/v1/messages/mget"), p))
}

async fn bounded_bytes(response: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    if !response.status().is_success() {
        return Err(ChannelError::Protocol(format!(
            "upstream http {}",
            response.status().as_u16()
        )));
    }
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(ChannelError::Protocol("response exceeds size limit".into()));
    }
    let mut bytes = Vec::new();
    let mut response = response;
    while let Some(chunk) = response.chunk().await? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(ChannelError::Protocol("response exceeds size limit".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
