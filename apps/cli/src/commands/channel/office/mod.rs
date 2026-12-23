mod api;
mod docs;
pub(crate) mod drive;
mod wiki;
mod workspace;

use super::*;
pub use api::{Api, execute as exec_api};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
pub use docs::{Docs, execute as exec_docs};
pub use drive::{Drive, execute as exec_drive};
use std::fs;
pub use wiki::{Wiki, execute as exec_wiki};
pub use workspace::{
    Approval, Bitable, Calendar, Contact, Sheets, Task, exec_approval, exec_bitable, exec_calendar,
    exec_contact, exec_sheets, exec_task,
};

#[derive(Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Actor {
    #[default]
    #[value(name = "bot")]
    Bot,
    #[value(name = "user")]
    User,
}

impl Actor {
    pub(crate) fn wire(self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::User => "user",
        }
    }
}

#[derive(Subcommand)]
pub enum Office {
    DocGet {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        document_id: String,
    },
    DocRaw {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        document_id: String,
    },
    DocBlocks {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        document_id: String,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    DocCreate {
        #[command(flatten)]
        target: Target,
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long)]
        folder_token: Option<String>,
    },
    DocAppend {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        document_id: String,
        #[arg(long)]
        block_id: String,
        #[arg(long)]
        children_json: String,
        #[arg(long)]
        index: Option<i32>,
    },
    DocUpdate {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        document_id: String,
        #[arg(long)]
        block_id: String,
        #[arg(long)]
        payload_json: String,
    },
    WikiSpaces {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    WikiNodes {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        space_id: String,
        #[arg(long)]
        parent_node_token: Option<String>,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    WikiGet {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        token: String,
        #[arg(long)]
        obj_type: Option<String>,
    },
    WikiCreate {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        space_id: String,
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long)]
        parent_node_token: Option<String>,
        #[arg(long, default_value = "docx")]
        obj_type: String,
        #[arg(long, default_value = "origin")]
        node_type: String,
    },
    DriveList {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        folder_token: Option<String>,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    DriveMeta {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        doc_token: String,
        #[arg(long)]
        doc_type: String,
    },
    DriveMkdir {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        folder_token: String,
    },
    DriveUpload {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        file: String,
        #[arg(long)]
        parent_node: String,
        #[arg(long, default_value_t = false)]
        media: bool,
        #[arg(long)]
        parent_type: Option<String>,
        #[arg(long)]
        file_name: Option<String>,
    },
    DriveDownload {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        file_token: String,
        #[arg(long)]
        out: Option<String>,
    },
    Raw {
        #[command(flatten)]
        target: Target,
        #[arg(long, alias = "body", conflicts_with = "payload_file")]
        payload: Option<String>,
        #[arg(long, alias = "json-file", conflicts_with = "payload")]
        payload_file: Option<String>,
    },
}

pub(crate) fn read_json_input(inline: Option<&str>, file: Option<&str>) -> Result<Value> {
    let raw = match (inline, file) {
        (Some(text), None) => text.to_string(),
        (None, Some(path)) if path == "-" => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
            text
        }
        (None, Some(path)) => fs::read_to_string(path)?,
        _ => return Err("pass --payload or --payload-file".into()),
    };
    Ok(serde_json::from_str(&raw)?)
}

pub(crate) async fn dispatch_office(
    c: &Client,
    target: &Target,
    actor: Actor,
    action: Value,
    download_out: Option<&str>,
) -> Result {
    if let Some(path) = download_out {
        drive::validate_download_path(path)?;
    }
    let id = resolve_optional(c, target).await?;
    let body = json!({
        "action": action,
        "actor_kind": actor.wire(),
    });
    let resp = c.post(&format!("channels/{id}/office"), body).await?;
    if let Some(path) = download_out {
        let encoded = resp["data"]["data_base64"]
            .as_str()
            .ok_or("missing data_base64 in drive_download response")?;
        fs::write(path, B64.decode(encoded)?)?;
    }
    Ok(resp)
}

pub async fn execute(c: &Client, cmd: &Office) -> Result {
    let (target, payload, download_out) = legacy_action(cmd)?;
    let id = resolve_optional(c, target).await?;
    let resp = c.post(&format!("channels/{id}/office"), payload).await?;
    if let Some(path) = download_out {
        drive::validate_download_path(path)?;
        let encoded = resp["data"]["data_base64"]
            .as_str()
            .ok_or("missing data_base64 in drive_download response")?;
        fs::write(path, B64.decode(encoded)?)?;
    }
    Ok(resp)
}

fn legacy_action(cmd: &Office) -> Result<(&Target, Value, Option<&str>)> {
    match cmd {
        Office::DocGet {
            target,
            document_id,
        } => Ok((
            target,
            json!({"action": "doc_get", "document_id": document_id}),
            None,
        )),
        Office::DocRaw {
            target,
            document_id,
        } => Ok((
            target,
            json!({"action": "doc_raw_content", "document_id": document_id}),
            None,
        )),
        Office::DocBlocks {
            target,
            document_id,
            page_size,
            page_token,
        } => Ok((
            target,
            json!({"action": "doc_list_blocks", "document_id": document_id, "page_size": page_size, "page_token": page_token}),
            None,
        )),
        Office::DocCreate {
            target,
            title,
            folder_token,
        } => Ok((
            target,
            json!({"action": "doc_create", "title": title, "folder_token": folder_token}),
            None,
        )),
        Office::DocAppend {
            target,
            document_id,
            block_id,
            children_json,
            index,
        } => Ok((
            target,
            json!({"action": "doc_append_blocks", "document_id": document_id, "block_id": block_id, "children": serde_json::from_str::<Value>(children_json)?, "index": index}),
            None,
        )),
        Office::DocUpdate {
            target,
            document_id,
            block_id,
            payload_json,
        } => Ok((
            target,
            json!({"action": "doc_update_block", "document_id": document_id, "block_id": block_id, "payload": serde_json::from_str::<Value>(payload_json)?}),
            None,
        )),
        Office::WikiSpaces {
            target,
            page_size,
            page_token,
        } => Ok((
            target,
            json!({"action": "wiki_list_spaces", "page_size": page_size, "page_token": page_token}),
            None,
        )),
        Office::WikiNodes {
            target,
            space_id,
            parent_node_token,
            page_size,
            page_token,
        } => Ok((
            target,
            json!({"action": "wiki_list_nodes", "space_id": space_id, "parent_node_token": parent_node_token, "page_size": page_size, "page_token": page_token}),
            None,
        )),
        Office::WikiGet {
            target,
            token,
            obj_type,
        } => Ok((
            target,
            json!({"action": "wiki_get_node", "token": token, "obj_type": obj_type}),
            None,
        )),
        Office::WikiCreate {
            target,
            space_id,
            title,
            parent_node_token,
            obj_type,
            node_type,
        } => Ok((
            target,
            json!({"action": "wiki_create_node", "space_id": space_id, "obj_type": obj_type, "node_type": node_type, "parent_node_token": parent_node_token, "title": title}),
            None,
        )),
        Office::DriveList {
            target,
            folder_token,
            page_size,
            page_token,
        } => Ok((
            target,
            json!({"action": "drive_list_files", "folder_token": folder_token, "page_size": page_size, "page_token": page_token}),
            None,
        )),
        Office::DriveMeta {
            target,
            doc_token,
            doc_type,
        } => Ok((
            target,
            json!({"action": "drive_file_meta", "request_docs": [{"doc_token": doc_token, "doc_type": doc_type}]}),
            None,
        )),
        Office::DriveMkdir {
            target,
            name,
            folder_token,
        } => Ok((
            target,
            json!({"action": "drive_create_folder", "name": name, "folder_token": folder_token}),
            None,
        )),
        Office::DriveUpload {
            target,
            file,
            parent_node,
            media,
            parent_type,
            file_name,
        } => Ok((
            target,
            drive::upload_payload(
                file,
                parent_node,
                *media,
                parent_type.as_deref(),
                file_name.as_deref(),
            )?,
            None,
        )),
        Office::DriveDownload {
            target,
            file_token,
            out,
        } => Ok((
            target,
            json!({"action": "drive_download", "file_token": file_token}),
            out.as_deref(),
        )),
        Office::Raw {
            target,
            payload,
            payload_file,
        } => Ok((
            target,
            read_json_input(payload.as_deref(), payload_file.as_deref())?,
            None,
        )),
    }
}
