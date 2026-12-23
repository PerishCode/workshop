use super::TenantTokenCache;
use crate::{ChannelError, Result, vault::ChannelVault};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use workshop_core::{CapabilityScope, CredentialHandle, HostRole};

const DEFAULT_API_BASE: &str = "https://open.feishu.cn";
const JSON_LIMIT: usize = 2 * 1024 * 1024;
const RESOURCE_LIMIT: usize = 10 * 1024 * 1024;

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
    ListChats {
        page_size: Option<u32>,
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
    pub async fn execute(&self, command: &ImReadCommand) -> Result<serde_json::Value> {
        let secret = self.vault.resolve_bot(
            HostRole::Delivery,
            &command.credential,
            CapabilityScope::Delivery,
        )?;
        let base = command
            .api_base
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/');
        let token = self
            .tokens
            .get_or_refresh(
                command.credential.channel_id,
                command.credential.generation,
                base,
                &secret,
            )
            .await?;
        let result = match &command.query {
            ImReadQuery::DownloadResource {
                message_id,
                file_key,
                resource_type,
            } => {
                validate_resource_type(resource_type)?;
                let url = resource_url(base, message_id, file_key);
                let http = self.tokens.http();
                let bearer = token.as_str();
                let response = resource_response(http, &url, bearer, resource_type).await?;
                let bytes = bounded_bytes(response, RESOURCE_LIMIT).await?;
                let content_type = "application/octet-stream".to_string();
                let hash = hex::encode(Sha256::digest(&bytes));
                serde_json::json!({"content_type": content_type, "byte_len": bytes.len(), "sha256": hash, "data_base64": B64.encode(bytes)})
            }
            query => {
                let (url, params) = query_url(base, query)?;
                let http = self.tokens.http();
                let bearer = token.as_str();
                let response = json_response(http, &url, bearer, &params).await?;
                let bytes = bounded_bytes(response, JSON_LIMIT).await?;
                parse_json(&bytes)?
            }
        };
        Ok(result)
    }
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
fn validate_id(value: &str, label: &str) -> Result<()> {
    let bad = value.is_empty()
        || value.contains("..")
        || value
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '?' | '#') || c.is_whitespace());
    if bad {
        return Err(ChannelError::Protocol(format!("invalid {label}")));
    }
    Ok(())
}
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
        ImReadQuery::DownloadResource { .. } => {
            Err(ChannelError::Protocol("invalid read query".into()))
        }
    }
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
