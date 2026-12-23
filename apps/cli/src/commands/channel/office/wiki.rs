use super::{Actor, dispatch_office};
use crate::commands::channel::Target;
use crate::commands::{Client, Result};
use clap::Subcommand;
use serde_json::json;

#[derive(Subcommand)]
pub enum Wiki {
    Spaces {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        page_size: Option<u32>,
        #[arg(long)]
        page_token: Option<String>,
    },
    Node {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        token: String,
        #[arg(long)]
        obj_type: Option<String>,
    },
    Nodes {
        #[command(flatten)]
        target: Target,
        #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
        actor: Actor,
        #[arg(long)]
        space_id: String,
        #[arg(long)]
        parent_node_token: Option<String>,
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
}

pub async fn execute(c: &Client, cmd: &Wiki) -> Result {
    match cmd {
        Wiki::Spaces {
            target,
            actor,
            page_size,
            page_token,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "wiki_list_spaces", "page_size": page_size, "page_token": page_token}),
                None,
            )
            .await
        }
        Wiki::Node {
            target,
            actor,
            token,
            obj_type,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "wiki_get_node", "token": token, "obj_type": obj_type}),
                None,
            )
            .await
        }
        Wiki::Nodes {
            target,
            actor,
            space_id,
            parent_node_token,
            page_size,
            page_token,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "wiki_list_nodes", "space_id": space_id, "parent_node_token": parent_node_token, "page_size": page_size, "page_token": page_token}),
                None,
            )
            .await
        }
        Wiki::Create {
            target,
            actor,
            space_id,
            title,
            parent_node_token,
            obj_type,
            node_type,
        } => {
            dispatch_office(
                c,
                target,
                *actor,
                json!({"action": "wiki_create_node", "space_id": space_id, "obj_type": obj_type, "node_type": node_type, "parent_node_token": parent_node_token, "title": title}),
                None,
            )
            .await
        }
    }
}
