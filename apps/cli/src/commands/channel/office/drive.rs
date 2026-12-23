use super::{Actor, dispatch_office};
use crate::commands::channel::Target;
use crate::commands::{Client, Result};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Component, Path},
};

#[derive(Subcommand)]
pub enum Drive {
    List {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        folder_token: Option<String>,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Meta {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        doc_token: String,
        #[arg(long)]
        doc_type: String,
    },
    Mkdir {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        name: String,
        #[arg(long, default_value = "")]
        folder_token: String,
    },
    Upload {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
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
    Download {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        file_token: String,
        #[arg(long)]
        out: Option<String>,
    },
    #[command(name = "permissions-list")]
    PermissionsList {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        token: String,
        #[arg(long = "type")]
        doc_type: String,
    },
    #[command(name = "permissions-add")]
    PermissionsAdd {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        token: String,
        #[arg(long = "type")]
        doc_type: String,
        #[arg(long)]
        member_type: String,
        #[arg(long)]
        member_id: String,
        #[arg(long)]
        perm: String,
    },
}

pub(crate) fn validate_download_path(raw: &str) -> Result<()> {
    if raw.trim().is_empty() || raw.contains('\0') {
        return Err("invalid download output path".into());
    }
    let path = Path::new(raw);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("download output path must not contain '..'".into());
    }
    if path.exists() && path.is_dir() {
        return Err("download output path must be a file, not a directory".into());
    }
    Ok(())
}

pub(crate) fn upload_payload(
    file: &str,
    parent_node: &str,
    media: bool,
    parent_type: Option<&str>,
    file_name: Option<&str>,
) -> Result<Value> {
    let bytes = fs::read(file)?;
    let name = file_name
        .map(str::to_owned)
        .or_else(|| {
            Path::new(file)
                .file_name()
                .and_then(|v| v.to_str())
                .map(str::to_owned)
        })
        .ok_or("unable to derive file_name from --file")?;
    let ptype = parent_type
        .map(str::to_owned)
        .unwrap_or_else(|| if media { "docx_image" } else { "explorer" }.into());
    Ok(json!({
        "action": "drive_upload",
        "file_name": name,
        "parent_type": ptype,
        "parent_node": parent_node,
        "data_base64": B64.encode(bytes),
    }))
}

pub async fn execute(c: &Client, cmd: &Drive) -> Result {
    match cmd {
        Drive::List {
            target,
            actor,
            folder_token,
            page_size,
            page_token,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "drive_list_files", "folder_token": folder_token, "page_size": page_size, "page_token": page_token}),
                None,
            )
            .await
        }
        Drive::Meta {
            target,
            actor,
            doc_token,
            doc_type,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "drive_file_meta", "request_docs": [{"doc_token": doc_token, "doc_type": doc_type}]}),
                None,
            )
            .await
        }
        Drive::Mkdir {
            target,
            actor,
            name,
            folder_token,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "drive_create_folder", "name": name, "folder_token": folder_token}),
                None,
            )
            .await
        }
        Drive::Upload {
            target,
            actor,
            file,
            parent_node,
            media,
            parent_type,
            file_name,
        } => {
            let body = upload_payload(
                file,
                parent_node,
                *media,
                parent_type.as_deref(),
                file_name.as_deref(),
            )?;
            dispatch_office(c, target, *actor, body, None).await
        }
        Drive::Download {
            target,
            actor,
            file_token,
            out,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "drive_download", "file_token": file_token}),
                out.as_deref(),
            )
            .await
        }
        Drive::PermissionsList {
            target,
            actor,
            token,
            doc_type,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "drive_list_permissions", "token": token, "doc_type": doc_type}),
                None,
            )
            .await
        }
        Drive::PermissionsAdd {
            target,
            actor,
            token,
            doc_type,
            member_type,
            member_id,
            perm,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "drive_add_permission", "token": token, "doc_type": doc_type, "member_type": member_type, "member_id": member_id, "perm": perm}),
                None,
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::validate_download_path;

    #[test]
    fn download_path_rejects_traversal_and_invalid() {
        assert!(validate_download_path("out.bin").is_ok());
        assert!(validate_download_path("").is_err());
        assert!(validate_download_path("   ").is_err());
        assert!(validate_download_path("../escape.bin").is_err());
        assert!(validate_download_path("dir/../escape.bin").is_err());
        assert!(validate_download_path("bad\0name").is_err());
        assert!(validate_download_path(".").is_err());
    }
}
