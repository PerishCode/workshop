use super::MAX_DRIVE_BYTES;
use crate::{ChannelError, Result};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use reqwest::Method as M;
use serde_json::{Value, json};
use workshop_core::{OfficeAction as A, validate_office_file_name, validate_office_segment};

const MAX_DRIVE_B64_LEN: usize = (MAX_DRIVE_BYTES / 3 + 2) * 4;

pub(crate) type Q = Vec<(&'static str, String)>;

pub(crate) struct UploadSpec {
    pub url: String,
    pub file_name: String,
    pub parent_type: String,
    pub parent_node: String,
    pub bytes: Vec<u8>,
}

pub(crate) enum Plan {
    Json(M, String, Q, Option<Value>),
    Download(String),
    Upload(UploadSpec),
}

pub(super) fn proto(msg: impl Into<String>) -> ChannelError {
    ChannelError::Protocol(msg.into())
}
pub(super) fn get(url: String, q: Q) -> Result<Plan> {
    Ok(Plan::Json(M::GET, url, q, None))
}
pub(super) fn post(url: String, body: Value) -> Result<Plan> {
    Ok(Plan::Json(M::POST, url, vec![], Some(body)))
}
pub(super) fn put(url: String, body: Value) -> Result<Plan> {
    Ok(Plan::Json(M::PUT, url, vec![], Some(body)))
}
fn patch(url: String, body: Value) -> Result<Plan> {
    Ok(Plan::Json(M::PATCH, url, vec![], Some(body)))
}

pub(crate) fn build_plan(base: &str, action: &A) -> Result<Plan> {
    match action {
        A::DocGet { .. }
        | A::DocRawContent { .. }
        | A::DocListBlocks { .. }
        | A::DocCreate { .. }
        | A::DocAppendBlocks { .. }
        | A::DocUpdateBlock { .. } => build_docs(base, action),
        A::WikiListSpaces { .. }
        | A::WikiGetNode { .. }
        | A::WikiListNodes { .. }
        | A::WikiCreateNode { .. } => build_wiki(base, action),
        A::DriveListFiles { .. }
        | A::DriveFileMeta { .. }
        | A::DriveCreateFolder { .. }
        | A::DriveDownload { .. }
        | A::DriveUpload { .. }
        | A::DriveListPermissions { .. }
        | A::DriveAddPermission { .. } => build_drive(base, action),
        _ => super::space::build_workspace(base, action),
    }
}

fn build_docs(base: &str, action: &A) -> Result<Plan> {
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
        _ => unreachable!(),
    }
}

fn build_wiki(base: &str, action: &A) -> Result<Plan> {
    match action {
        A::WikiListSpaces {
            page_size: ps,
            page_token: pt,
        } => get(
            format!("{base}/open-apis/wiki/v2/spaces"),
            paged(*ps, 50, pt.as_deref()),
        ),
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
        _ => unreachable!(),
    }
}

fn build_drive(base: &str, action: &A) -> Result<Plan> {
    match action {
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
        A::DriveListPermissions { token, doc_type } => {
            seg(token, "token")?;
            seg(doc_type, "doc_type")?;
            let url = format!("{base}/open-apis/drive/v1/permissions/{token}/members");
            get(url, vec![("type", doc_type.clone())])
        }
        A::DriveAddPermission {
            token,
            doc_type,
            member_type,
            member_id,
            perm,
        } => {
            seg(token, "token")?;
            seg(doc_type, "doc_type")?;
            seg(member_type, "member_type")?;
            seg(member_id, "member_id")?;
            seg(perm, "perm")?;
            let url = format!("{base}/open-apis/drive/v1/permissions/{token}/members");
            let body = json!({"member_type": member_type, "member_id": member_id, "perm": perm});
            Ok(Plan::Json(
                M::POST,
                url,
                vec![("type", doc_type.clone())],
                Some(body),
            ))
        }
        _ => unreachable!(),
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

pub(super) fn opt_seg(value: &Option<String>, label: &str) -> Result<()> {
    value.as_deref().map_or(Ok(()), |v| seg(v, label))
}
pub(super) fn seg(value: &str, label: &str) -> Result<()> {
    validate_office_segment(value, label).map_err(proto)
}
pub(super) fn opt_json(target: &mut Value, key: &str, value: &Option<String>) {
    if let Some(v) = value {
        target[key] = json!(v);
    }
}
pub(super) fn opt_q(query: &mut Q, key: &'static str, value: &Option<String>) {
    if let Some(v) = value {
        query.push((key, v.clone()));
    }
}
pub(super) fn paged(size: Option<u32>, max: u32, token: Option<&str>) -> Q {
    let mut q = Vec::new();
    if let Some(n) = size {
        q.push(("page_size", n.clamp(1, max).to_string()));
    }
    if let Some(t) = token {
        q.push(("page_token", t.to_string()));
    }
    q
}
