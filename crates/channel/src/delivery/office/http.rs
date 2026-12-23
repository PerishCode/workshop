use super::{MAX_DRIVE_BYTES, plan::UploadSpec};
use crate::{ChannelError, Result};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use reqwest::Method as M;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use workshop_core::redact_channel_text;

const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;

fn proto(msg: impl Into<String>) -> ChannelError {
    ChannelError::Protocol(msg.into())
}

fn net_err(err: reqwest::Error, secrets: &[&str]) -> ChannelError {
    proto(redact_channel_text(&err.to_string(), secrets))
}

pub(crate) async fn send_json(
    http: &reqwest::Client,
    method: M,
    url: &str,
    token: &str,
    query: &[(&'static str, String)],
    body: Option<Value>,
    secrets: &[&str],
) -> Result<Value> {
    let mut req = http.request(method, url).bearer_auth(token);
    if !query.is_empty() {
        req = req.query(query);
    }
    if let Some(payload) = body {
        req = req.json(&payload);
    }
    let resp = req.send().await.map_err(|e| net_err(e, secrets))?;
    parse_envelope(resp, secrets).await
}

pub(crate) async fn download_file(
    http: &reqwest::Client,
    url: &str,
    token: &str,
    secrets: &[&str],
) -> Result<Value> {
    let resp = http
        .get(url)
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| net_err(e, secrets))?;
    if !resp.status().is_success() {
        return Err(proto(format!("upstream http {}", resp.status().as_u16())));
    }
    let ctype = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let bytes = read_bounded(resp, MAX_DRIVE_BYTES).await?;
    let sha256 = hex::encode(Sha256::digest(&bytes));
    Ok(
        json!({ "content_type": ctype, "byte_len": bytes.len(), "sha256": sha256, "data_base64": B64.encode(&bytes) }),
    )
}

pub(crate) async fn upload_file(
    http: &reqwest::Client,
    spec: &UploadSpec,
    token: &str,
    secrets: &[&str],
) -> Result<Value> {
    let boundary = format!("workshop-upload-{}", Uuid::new_v4().simple());
    let body = build_multipart(&boundary, spec);
    let ctype = format!("multipart/form-data; boundary={boundary}");
    let req = http
        .post(&spec.url)
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_TYPE, ctype);
    let resp = req
        .body(body)
        .send()
        .await
        .map_err(|e| net_err(e, secrets))?;
    parse_envelope(resp, secrets).await
}

fn build_multipart(b: &str, spec: &UploadSpec) -> Vec<u8> {
    let size = spec.bytes.len().to_string();
    let mut out = Vec::with_capacity(spec.bytes.len() + 512);
    let fields = [
        ("file_name", spec.file_name.as_str()),
        ("parent_type", spec.parent_type.as_str()),
        ("parent_node", spec.parent_node.as_str()),
        ("size", size.as_str()),
    ];
    for (k, v) in fields {
        let p = format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n");
        out.extend_from_slice(p.as_bytes());
    }
    let head = format!(
        "--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
        spec.file_name
    );
    out.extend_from_slice(head.as_bytes());
    out.extend_from_slice(&spec.bytes);
    out.extend_from_slice(format!("\r\n--{b}--\r\n").as_bytes());
    out
}

async fn parse_envelope(resp: reqwest::Response, secrets: &[&str]) -> Result<Value> {
    let status = resp.status();
    let bytes = read_bounded(resp, MAX_JSON_BYTES).await?;
    let parsed: Value = serde_json::from_slice(&bytes)
        .map_err(|_| proto(format!("invalid json after http {}", status.as_u16())))?;
    let code = parsed.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
    if code != 0 {
        let msg = parsed
            .get("msg")
            .and_then(|v| v.as_str())
            .unwrap_or("feishu api error");
        return Err(proto(format!(
            "feishu api {code}: {}",
            redact_channel_text(msg, secrets)
        )));
    }
    if !status.is_success() {
        return Err(proto(format!("upstream http {}", status.as_u16())));
    }
    Ok(parsed.get("data").cloned().unwrap_or_else(|| json!({})))
}

pub(crate) async fn read_bounded(mut resp: reqwest::Response, limit: usize) -> Result<Vec<u8>> {
    if resp.content_length().is_some_and(|n| n > limit as u64) {
        return Err(proto("response exceeds size limit"));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await? {
        if bytes.len().saturating_add(chunk.len()) > limit {
            return Err(proto("response exceeds size limit"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
