use super::{Actor, dispatch_office};
use crate::commands::channel::Target;
use crate::commands::{Client, Result};
use clap::Subcommand;
use serde_json::{Value, json};
use std::fs;
use workshop_core::markdown_to_docx_blocks;

#[derive(Subcommand)]
pub enum Docs {
    Get {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        document_id: String,
    },
    #[command(name = "fetch-markdown")]
    FetchMarkdown {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        document_id: String,
    },
    Blocks {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        document_id: String,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Create {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long, allow_hyphen_values = true)]
        title: String,
        #[arg(long)]
        folder_token: Option<String>,
    },
    Append {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        document_id: String,
        #[arg(long)]
        block_id: String,
        #[arg(long, conflicts_with_all = ["markdown", "markdown_file"])]
        children_json: Option<String>,
        #[arg(long, conflicts_with_all = ["children_json", "markdown_file"])]
        markdown: Option<String>,
        #[arg(long, conflicts_with_all = ["children_json", "markdown"])]
        markdown_file: Option<String>,
        #[arg(long)]
        index: Option<i32>,
    },
    Update {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        document_id: String,
        #[arg(long)]
        block_id: String,
        #[arg(long)]
        payload_json: String,
    },
}

fn resolve_children(
    children_json: Option<&str>,
    markdown: Option<&str>,
    markdown_file: Option<&str>,
) -> Result<Value> {
    if let Some(raw) = children_json {
        return Ok(serde_json::from_str(raw)?);
    }
    if let Some(md) = markdown {
        return Ok(Value::Array(markdown_to_docx_blocks(md)));
    }
    if let Some(path) = markdown_file {
        let md = fs::read_to_string(path)?;
        return Ok(Value::Array(markdown_to_docx_blocks(&md)));
    }
    Err("pass --children-json, --markdown, or --markdown-file".into())
}

pub async fn execute(c: &Client, cmd: &Docs) -> Result {
    match cmd {
        Docs::Get {
            target,
            actor,
            document_id,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "doc_get", "document_id": document_id}),
                None,
            )
            .await
        }
        Docs::FetchMarkdown {
            target,
            actor,
            document_id,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "doc_raw_content", "document_id": document_id}),
                None,
            )
            .await
        }
        Docs::Blocks {
            target,
            actor,
            document_id,
            page_size,
            page_token,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "doc_list_blocks", "document_id": document_id, "page_size": page_size, "page_token": page_token}),
                None,
            )
            .await
        }
        Docs::Create {
            target,
            actor,
            title,
            folder_token,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "doc_create", "title": title, "folder_token": folder_token}),
                None,
            )
            .await
        }
        Docs::Append {
            target,
            actor,
            document_id,
            block_id,
            children_json,
            markdown,
            markdown_file,
            index,
        } => {
            let children = resolve_children(
                children_json.as_deref(),
                markdown.as_deref(),
                markdown_file.as_deref(),
            )?;
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "doc_append_blocks", "document_id": document_id, "block_id": block_id, "children": children, "index": index}),
                None,
            )
            .await
        }
        Docs::Update {
            target,
            actor,
            document_id,
            block_id,
            payload_json,
        } => {
            let payload: Value = serde_json::from_str(payload_json)?;
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "doc_update_block", "document_id": document_id, "block_id": block_id, "payload": payload}),
                None,
            )
            .await
        }
    }
}
