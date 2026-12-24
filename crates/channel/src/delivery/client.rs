use super::TenantTokenCache;
use crate::{ChannelError, Result, vault::ChannelVault};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use workshop_core::{ActorKind, CapabilityScope, CredentialHandle, HostRole};
use zeroize::Zeroizing;

const DEFAULT_API_BASE: &str = "https://open.feishu.cn";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    File,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DeliveryAction {
    SendMessage {
        receive_id_type: String,
        receive_id: String,
        msg_type: String,
        content: String,
    },
    ReplyMessage {
        message_id: String,
        msg_type: String,
        content: String,
        #[serde(default)]
        reply_in_thread: bool,
    },
    PatchCard {
        message_id: String,
        card: serde_json::Value,
    },
    AddReaction {
        message_id: String,
        emoji_type: String,
    },
    EditMessage {
        message_id: String,
        msg_type: String,
        content: String,
    },
    DeleteReaction {
        message_id: String,
        reaction_id: String,
    },
    DeleteMessage {
        message_id: String,
    },
    UploadMedia {
        kind: MediaKind,
        file_name: String,
        content_type: String,
        data_base64: String,
    },
}

impl DeliveryAction {
    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::SendMessage { .. } => "send_message",
            Self::ReplyMessage { .. } => "reply_message",
            Self::PatchCard { .. } => "patch_card",
            Self::AddReaction { .. } => "add_reaction",
            Self::EditMessage { .. } => "edit_message",
            Self::DeleteReaction { .. } => "delete_reaction",
            Self::DeleteMessage { .. } => "delete_message",
            Self::UploadMedia { .. } => "upload_media",
        }
    }

    pub fn target_label(&self) -> String {
        match self {
            Self::SendMessage {
                receive_id_type,
                receive_id,
                ..
            } => format!("{receive_id_type}:{receive_id}"),
            Self::ReplyMessage { message_id, .. }
            | Self::PatchCard { message_id, .. }
            | Self::AddReaction { message_id, .. } => format!("message:{message_id}"),
            Self::EditMessage { message_id, .. } | Self::DeleteReaction { message_id, .. } => {
                format!("message:{message_id}")
            }
            Self::DeleteMessage { message_id } => format!("message:{message_id}"),
            Self::UploadMedia { file_name, .. } => format!("media:{file_name}"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeliveryCommand {
    pub idempotency_key: String,
    pub credential: CredentialHandle,
    #[serde(default)]
    pub api_base: Option<String>,
    pub action: DeliveryAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportResult {
    Applied {
        external_message_id: String,
        chat_id: Option<String>,
        summary: String,
    },
    FailedTerminal {
        code: String,
        reason: String,
    },
    Unknown {
        reason: String,
    },
}

pub type TransportFuture<'a> = Pin<Box<dyn Future<Output = Result<TransportResult>> + Send + 'a>>;

pub trait DeliveryTransport: Send + Sync {
    fn execute<'a>(&'a self, command: &'a DeliveryCommand) -> TransportFuture<'a>;
}

#[derive(Clone)]
pub struct FeishuDelivery {
    vault: ChannelVault,
    tokens: TenantTokenCache,
}

impl FeishuDelivery {
    pub fn new(vault: ChannelVault, tokens: TenantTokenCache) -> Self {
        Self { vault, tokens }
    }

    pub fn vault(&self) -> &ChannelVault {
        &self.vault
    }

    pub fn tokens(&self) -> &TenantTokenCache {
        &self.tokens
    }

    pub async fn send(&self, command: &DeliveryCommand) -> Result<TransportResult> {
        let base = command
            .api_base
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/');
        let token = self.resolve_token(base, &command.credential).await?;
        self.dispatch_http(base, &token, &command.action).await
    }

    async fn resolve_token(
        &self,
        base: &str,
        handle: &CredentialHandle,
    ) -> Result<Zeroizing<String>> {
        if handle.actor == ActorKind::User {
            let role = HostRole::Delivery;
            let scope = CapabilityScope::UserWrite;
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

    async fn dispatch_http(
        &self,
        base: &str,
        token: &str,
        action: &DeliveryAction,
    ) -> Result<TransportResult> {
        let response = dispatch_action_http(self.tokens.http(), base, token, action).await?;
        classify_response(response, action).await
    }
}

async fn dispatch_action_http(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    action: &DeliveryAction,
) -> Result<std::result::Result<reqwest::Response, reqwest::Error>> {
    match action {
        DeliveryAction::SendMessage {
            receive_id_type,
            receive_id,
            msg_type,
            content,
        } => {
            let args = (
                receive_id_type.as_str(),
                receive_id.as_str(),
                msg_type.as_str(),
                content.as_str(),
            );
            Ok(send_message(http, base, token, args).await)
        }
        DeliveryAction::ReplyMessage {
            message_id,
            msg_type,
            content,
            reply_in_thread,
        } => {
            let args = (
                message_id.as_str(),
                msg_type.as_str(),
                content.as_str(),
                *reply_in_thread,
            );
            Ok(reply_message(http, base, token, args).await)
        }
        DeliveryAction::PatchCard { message_id, card } => {
            patch_card(http, base, token, message_id, card).await
        }
        DeliveryAction::AddReaction {
            message_id,
            emoji_type,
        } => Ok(add_reaction(http, base, token, message_id, emoji_type).await),
        DeliveryAction::EditMessage {
            message_id,
            msg_type,
            content,
        } => Ok(edit_message(http, base, token, message_id, msg_type, content).await),
        DeliveryAction::DeleteReaction {
            message_id,
            reaction_id,
        } => Ok(delete_reaction(http, base, token, message_id, reaction_id).await),
        DeliveryAction::DeleteMessage { message_id } => {
            Ok(delete_message(http, base, token, message_id).await)
        }
        DeliveryAction::UploadMedia {
            kind,
            file_name,
            content_type,
            data_base64,
        } => {
            let args = (
                *kind,
                file_name.as_str(),
                content_type.as_str(),
                data_base64.as_str(),
            );
            upload_media(http, base, token, args).await
        }
    }
}

async fn send_message(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    args: (&str, &str, &str, &str),
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let (receive_id_type, receive_id, msg_type, content) = args;
    let url = format!("{base}/open-apis/im/v1/messages");
    let body = serde_json::json!({
        "receive_id": receive_id,
        "msg_type": msg_type,
        "content": content,
    });
    http.post(url)
        .bearer_auth(token)
        .query(&[("receive_id_type", receive_id_type)])
        .json(&body)
        .send()
        .await
}

async fn reply_message(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    args: (&str, &str, &str, bool),
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let (message_id, msg_type, content, reply_in_thread) = args;
    let url = format!("{base}/open-apis/im/v1/messages/{message_id}/reply");
    let body = serde_json::json!({
        "msg_type": msg_type,
        "content": content,
        "reply_in_thread": reply_in_thread,
    });
    http.post(url).bearer_auth(token).json(&body).send().await
}

async fn patch_card(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    message_id: &str,
    card: &serde_json::Value,
) -> Result<std::result::Result<reqwest::Response, reqwest::Error>> {
    let url = format!("{base}/open-apis/im/v1/messages/{message_id}");
    let serialized = serde_json::to_string(card)?;
    let body = serde_json::json!({ "content": serialized });
    Ok(http.patch(url).bearer_auth(token).json(&body).send().await)
}

async fn add_reaction(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    message_id: &str,
    emoji_type: &str,
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let url = format!("{base}/open-apis/im/v1/messages/{message_id}/reactions");
    let body = serde_json::json!({ "reaction_type": { "emoji_type": emoji_type } });
    http.post(url).bearer_auth(token).json(&body).send().await
}

async fn edit_message(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    message_id: &str,
    msg_type: &str,
    content: &str,
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let url = format!("{base}/open-apis/im/v1/messages/{message_id}");
    http.put(url)
        .bearer_auth(token)
        .json(&serde_json::json!({"msg_type": msg_type, "content": content}))
        .send()
        .await
}

async fn delete_reaction(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    message_id: &str,
    reaction_id: &str,
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let url = format!("{base}/open-apis/im/v1/messages/{message_id}/reactions/{reaction_id}");
    http.delete(url).bearer_auth(token).send().await
}

async fn delete_message(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    message_id: &str,
) -> std::result::Result<reqwest::Response, reqwest::Error> {
    let url = format!("{base}/open-apis/im/v1/messages/{message_id}");
    http.delete(url).bearer_auth(token).send().await
}

async fn upload_media(
    http: &reqwest::Client,
    base: &str,
    token: &str,
    args: (MediaKind, &str, &str, &str),
) -> Result<std::result::Result<reqwest::Response, reqwest::Error>> {
    let (kind, file_name, content_type, data_base64) = args;
    let bytes = B64
        .decode(data_base64)
        .map_err(|_| ChannelError::Protocol("invalid base64 media".into()))?;
    super::im::validate_upload(&bytes)?;
    let endpoint = match kind {
        MediaKind::Image => "images",
        MediaKind::File => "files",
    };
    let url = format!("{base}/open-apis/im/v1/{endpoint}");
    Ok(http
        .post(url)
        .bearer_auth(token)
        .header("content-type", content_type)
        .header("x-workshop-file-name", file_name)
        .body(bytes)
        .send()
        .await)
}

impl DeliveryTransport for FeishuDelivery {
    fn execute<'a>(&'a self, command: &'a DeliveryCommand) -> TransportFuture<'a> {
        Box::pin(async move { self.send(command).await })
    }
}

async fn classify_response(
    result: std::result::Result<reqwest::Response, reqwest::Error>,
    action: &DeliveryAction,
) -> Result<TransportResult> {
    let response = match result {
        Ok(resp) => resp,
        Err(err) => {
            return Ok(TransportResult::Unknown {
                reason: format!("transport ambiguous: {}", sanitize_error(&err.to_string())),
            });
        }
    };
    let status = response.status();
    let code_num = status.as_u16();
    if code_num == 408 || code_num == 429 || status.is_server_error() {
        return Ok(TransportResult::Unknown {
            reason: format!("ambiguous upstream http {code_num}"),
        });
    }
    let body_text = match response.text().await {
        Ok(text) => text,
        Err(_) => {
            return Ok(TransportResult::Unknown {
                reason: format!("response body unreadable after http {code_num}"),
            });
        }
    };
    let parsed: serde_json::Value = match serde_json::from_str(&body_text) {
        Ok(val) => val,
        Err(_) if status.is_client_error() => {
            return Ok(TransportResult::FailedTerminal {
                code: format!("http_{code_num}"),
                reason: format!("rejected with http {code_num}"),
            });
        }
        Err(_) => {
            return Ok(TransportResult::Unknown {
                reason: format!("malformed response body after http {code_num}"),
            });
        }
    };
    let api_code = parsed.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if !status.is_success() || api_code != 0 {
        let msg = parsed
            .get("msg")
            .and_then(|v| v.as_str())
            .unwrap_or("feishu rejected request");
        if status.is_client_error() || api_code > 0 {
            return Ok(TransportResult::FailedTerminal {
                code: format!("feishu_{api_code}"),
                reason: sanitize_error(msg),
            });
        }
        return Ok(TransportResult::Unknown {
            reason: format!("ambiguous api code {api_code}"),
        });
    }
    let external_id = extract_external_id(&parsed, action);
    let chat_id = parsed
        .pointer("/data/chat_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let DeliveryAction::DeleteMessage { message_id } = action {
        return Ok(TransportResult::Applied {
            external_message_id: message_id.clone(),
            chat_id: None,
            summary: "recalled".into(),
        });
    }
    Ok(TransportResult::Applied {
        external_message_id: external_id,
        chat_id,
        summary: format!("{} applied", action.kind_name()),
    })
}

fn extract_external_id(parsed: &serde_json::Value, action: &DeliveryAction) -> String {
    for ptr in [
        "/data/message_id",
        "/data/reaction_id",
        "/data/image_key",
        "/data/file_key",
    ] {
        if let Some(id) = parsed.pointer(ptr).and_then(|v| v.as_str()) {
            if !id.is_empty() {
                return id.to_string();
            }
        }
    }
    match action {
        DeliveryAction::PatchCard { message_id, .. } => message_id.clone(),
        _ => "applied".into(),
    }
}

fn sanitize_error(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() > 200 {
        format!("{}…", &trimmed[..200])
    } else {
        trimmed.to_string()
    }
}
