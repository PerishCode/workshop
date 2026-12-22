use super::{FeishuDelivery, TenantTokenCache};
use crate::{ChannelError, Result, vault::ChannelVault};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use reqwest::Method as M;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt;
use uuid::Uuid;
use workshop_core::{
    CapabilityScope, CredentialHandle, HostRole, OfficeAction as A, redact_channel_text,
    validate_office_file_name, validate_office_segment,
};
use zeroize::Zeroizing;

pub(crate) const DEFAULT_API_BASE: &str = "https://open.feishu.cn";
pub const MAX_DRIVE_BYTES: usize = 20 * 1024 * 1024;
const MAX_DRIVE_B64_LEN: usize = (MAX_DRIVE_BYTES / 3 + 2) * 4;
const MAX_JSON_BYTES: usize = 4 * 1024 * 1024;

type Q = Vec<(&'static str, String)>;

#[derive(Clone)]
pub struct FeishuCredentials {
    pub credential: CredentialHandle,
    pub api_base: Option<String>,
}
impl FeishuCredentials {
    pub fn new(credential: CredentialHandle) -> Self {
        Self {
            credential,
            api_base: None,
        }
    }
    pub fn with_api_base(credential: CredentialHandle, api_base: impl Into<String>) -> Self {
        Self {
            credential,
            api_base: Some(api_base.into()),
        }
    }
    pub(crate) fn base_url(&self) -> &str {
        self.api_base
            .as_deref()
            .unwrap_or(DEFAULT_API_BASE)
            .trim_end_matches('/')
    }
}
impl fmt::Debug for FeishuCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FeishuCredentials")
            .field("channel_id", &self.credential.channel_id)
            .field("generation", &self.credential.generation)
            .field("api_base", &self.api_base)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct OfficeCommand {
    pub credential: CredentialHandle,
    #[serde(default)]
    pub api_base: Option<String>,
    pub action: A,
}
impl fmt::Debug for OfficeCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OfficeCommand")
            .field("channel_id", &self.credential.channel_id)
            .field("action", &self.action.kind_name())
            .finish()
    }
}

#[derive(Clone)]
pub struct OfficeClient {
    vault: ChannelVault,
    tokens: TenantTokenCache,
}
impl fmt::Debug for OfficeClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OfficeClient").finish_non_exhaustive()
    }
}
impl OfficeClient {
    pub fn new(vault: ChannelVault, tokens: TenantTokenCache) -> Self {
        Self { vault, tokens }
    }
    pub fn from_delivery(delivery: &FeishuDelivery) -> Self {
        Self {
            vault: delivery.vault().clone(),
            tokens: delivery.tokens().clone(),
        }
    }
    pub async fn execute_command(&self, cmd: &OfficeCommand) -> Result<Value> {
        let creds = FeishuCredentials {
            credential: cmd.credential.clone(),
            api_base: cmd.api_base.clone(),
        };
        self.execute(&creds, &cmd.action).await
    }
    pub async fn execute(&self, creds: &FeishuCredentials, action: &A) -> Result<Value> {
        let plan = build_plan(creds.base_url(), action)?;
        let scope = CapabilityScope::Delivery;
        let secret = self
            .vault
            .resolve_bot(HostRole::Delivery, &creds.credential, scope)?;
        let base = creds.base_url();
        let app_secret = Zeroizing::new(secret.app_secret.clone());
        let cid = creds.credential.channel_id;
        let ver = creds.credential.generation;
        let token = self.tokens.get_or_refresh(cid, ver, base, &secret).await?;
        drop(secret);
        let secrets = [token.as_str(), app_secret.as_str()];
        let http = self.tokens.http();
        match plan {
            Plan::Json(m, url, q, body) => {
                send_json(http, m, &url, &token, &q, body, &secrets).await
            }
            Plan::Download(url) => download_file(http, &url, &token, &secrets).await,
            Plan::Upload(spec) => upload_file(http, &spec, &token, &secrets).await,
        }
    }
}

struct UploadSpec {
    url: String,
    file_name: String,
    parent_type: String,
    parent_node: String,
    bytes: Vec<u8>,
}

enum Plan {
    Json(M, String, Q, Option<Value>),
    Download(String),
    Upload(UploadSpec),
}

fn proto(msg: impl Into<String>) -> ChannelError {
    ChannelError::Protocol(msg.into())
}
fn get(url: String, q: Q) -> Result<Plan> {
    Ok(Plan::Json(M::GET, url, q, None))
}
fn post(url: String, body: Value) -> Result<Plan> {
    Ok(Plan::Json(M::POST, url, vec![], Some(body)))
}
fn patch(url: String, body: Value) -> Result<Plan> {
    Ok(Plan::Json(M::PATCH, url, vec![], Some(body)))
}

fn build_plan(base: &str, action: &A) -> Result<Plan> {
    match action {
        A::DocGet { document_id: id } => {
            seg(id, "document_id")?;
            get(format!("{base}/open-apis/docx/v1/documents/{id}"), vec![])
        }
        A::DocRawContent { document_id: id } => {
            seg(id, "document_id")?;
            let url = format!("{base}/open-apis/docx/v1/documents/{id}/raw_content");
            get(url, vec![])
        }
        A::DocListBlocks {
            document_id: id,
            page_size: ps,
            page_token: pt,
        } => {
            seg(id, "document_id")?;
            let url = format!("{base}/open-apis/docx/v1/documents/{id}/blocks");
            get(url, paged(*ps, 500, pt.as_deref()))
        }
        A::DocCreate {
            title,
            folder_token: ft,
        } => {
            if title.trim().is_empty() {
                return Err(proto("title must not be empty"));
            }
            opt_seg(ft, "folder_token")?;
            let mut body = json!({ "title": title });
            opt_json(&mut body, "folder_token", ft);
            post(format!("{base}/open-apis/docx/v1/documents"), body)
        }
        A::DocAppendBlocks {
            document_id: id,
            block_id: bid,
            children,
            index,
        } => {
            seg(id, "document_id")?;
            seg(bid, "block_id")?;
            let mut body = json!({ "children": children });
            if let Some(i) = index {
                body["index"] = json!(i);
            }
            let url = format!("{base}/open-apis/docx/v1/documents/{id}/blocks/{bid}/children");
            post(url, body)
        }
        A::DocUpdateBlock {
            document_id: id,
            block_id: bid,
            payload,
        } => {
            seg(id, "document_id")?;
            seg(bid, "block_id")?;
            let url = format!("{base}/open-apis/docx/v1/documents/{id}/blocks/{bid}");
            patch(url, payload.clone())
        }
        A::WikiListSpaces {
            page_size: ps,
            page_token: pt,
        } => {
            let url = format!("{base}/open-apis/wiki/v2/spaces");
            get(url, paged(*ps, 50, pt.as_deref()))
        }
        A::WikiGetNode {
            token,
            obj_type: ot,
        } => {
            seg(token, "token")?;
            opt_seg(ot, "obj_type")?;
            let mut q = vec![("token", token.clone())];
            opt_q(&mut q, "obj_type", ot);
            get(format!("{base}/open-apis/wiki/v2/spaces/get_node"), q)
        }
        A::WikiListNodes {
            space_id: sid,
            parent_node_token: pnt,
            page_size: ps,
            page_token: pt,
        } => {
            seg(sid, "space_id")?;
            opt_seg(pnt, "parent_node_token")?;
            let mut q = paged(*ps, 50, pt.as_deref());
            opt_q(&mut q, "parent_node_token", pnt);
            get(format!("{base}/open-apis/wiki/v2/spaces/{sid}/nodes"), q)
        }
        A::WikiCreateNode {
            space_id: sid,
            obj_type: ot,
            node_type: nt,
            parent_node_token: pnt,
            title,
        } => {
            seg(sid, "space_id")?;
            seg(ot, "obj_type")?;
            seg(nt, "node_type")?;
            opt_seg(pnt, "parent_node_token")?;
            let mut body = json!({ "obj_type": ot, "node_type": nt });
            opt_json(&mut body, "parent_node_token", pnt);
            opt_json(&mut body, "title", title);
            post(format!("{base}/open-apis/wiki/v2/spaces/{sid}/nodes"), body)
        }
        A::DriveListFiles {
            folder_token: ft,
            page_size: ps,
            page_token: pt,
        } => {
            opt_seg(ft, "folder_token")?;
            let mut q = paged(*ps, 200, pt.as_deref());
            opt_q(&mut q, "folder_token", ft);
            get(format!("{base}/open-apis/drive/v1/files"), q)
        }
        A::DriveFileMeta { request_docs } => build_meta_plan(base, request_docs),
        A::DriveCreateFolder {
            name,
            folder_token: ft,
        } => {
            validate_office_file_name(name, "name").map_err(proto)?;
            if !ft.is_empty() {
                seg(ft, "folder_token")?;
            }
            let body = json!({ "name": name, "folder_token": ft });
            post(
                format!("{base}/open-apis/drive/v1/files/create_folder"),
                body,
            )
        }
        A::DriveDownload { file_token: ft } => {
            seg(ft, "file_token")?;
            Ok(Plan::Download(format!(
                "{base}/open-apis/drive/v1/files/{ft}/download"
            )))
        }
        A::DriveUpload {
            file_name: n,
            parent_type: t,
            parent_node: p,
            data_base64: d,
        } => build_upload(base, n, t, p, d),
    }
}

fn build_meta_plan(base: &str, docs: &[workshop_core::DriveDocRef]) -> Result<Plan> {
    if docs.is_empty() {
        return Err(proto("request_docs must not be empty"));
    }
    for d in docs {
        seg(&d.doc_token, "doc_token")?;
        seg(&d.doc_type, "doc_type")?;
    }
    let url = format!("{base}/open-apis/drive/v1/metas/batch_query");
    post(url, json!({ "request_docs": docs }))
}

fn build_upload(base: &str, name: &str, ptype: &str, pnode: &str, b64: &str) -> Result<Plan> {
    validate_office_file_name(name, "file_name").map_err(proto)?;
    seg(ptype, "parent_type")?;
    seg(pnode, "parent_node")?;
    if b64.len() > MAX_DRIVE_B64_LEN {
        return Err(proto("drive upload exceeds 20 MiB limit"));
    }
    let bytes = B64
        .decode(b64)
        .map_err(|_| proto("invalid base64 payload"))?;
    if bytes.len() > MAX_DRIVE_BYTES {
        return Err(proto("drive upload exceeds 20 MiB limit"));
    }
    let ep = if ptype == "explorer" {
        "files/upload_all"
    } else {
        "medias/upload_all"
    };
    Ok(Plan::Upload(UploadSpec {
        url: format!("{base}/open-apis/drive/v1/{ep}"),
        file_name: name.into(),
        parent_type: ptype.into(),
        parent_node: pnode.into(),
        bytes,
    }))
}

fn opt_seg(value: &Option<String>, label: &str) -> Result<()> {
    value.as_deref().map_or(Ok(()), |v| seg(v, label))
}
fn seg(value: &str, label: &str) -> Result<()> {
    validate_office_segment(value, label).map_err(proto)
}
fn opt_json(target: &mut Value, key: &str, value: &Option<String>) {
    if let Some(v) = value {
        target[key] = json!(v);
    }
}
fn opt_q(query: &mut Q, key: &'static str, value: &Option<String>) {
    if let Some(v) = value {
        query.push((key, v.clone()));
    }
}
fn paged(size: Option<u32>, max: u32, token: Option<&str>) -> Q {
    let mut q = Vec::new();
    if let Some(n) = size {
        q.push(("page_size", n.clamp(1, max).to_string()));
    }
    if let Some(t) = token {
        q.push(("page_token", t.to_string()));
    }
    q
}
fn net_err(err: reqwest::Error, secrets: &[&str]) -> ChannelError {
    proto(redact_channel_text(&err.to_string(), secrets))
}

async fn send_json(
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

async fn download_file(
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

async fn upload_file(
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
