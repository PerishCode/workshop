use super::feishu::{ScopeArgs, read_call};
use super::*;

#[derive(Args, Clone, Default)]
pub struct PageArgs {
    #[arg(long)]
    pub page_size: Option<u32>,
    #[arg(long)]
    pub page_token: Option<String>,
}

#[derive(Args, Clone, Default)]
pub struct TimeArgs {
    #[arg(long)]
    pub start_time: Option<String>,
    #[arg(long)]
    pub end_time: Option<String>,
}

#[derive(Subcommand)]
pub enum ChatsCmd {
    List {
        #[command(flatten)]
        scope: ScopeArgs,
        #[command(flatten)]
        page: PageArgs,
    },
    Get {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        chat_id: String,
    },
    Search {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        query: String,
        #[arg(long)]
        user_id_type: Option<String>,
        #[command(flatten)]
        page: PageArgs,
    },
    Members {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        chat_id: String,
        #[arg(long)]
        member_id_type: Option<String>,
        #[command(flatten)]
        page: PageArgs,
    },
}

#[derive(Subcommand)]
pub enum MessagesCmd {
    List {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, default_value = "chat")]
        container_type: String,
        #[arg(long)]
        container_id: String,
        #[command(flatten)]
        time: TimeArgs,
        #[command(flatten)]
        page: PageArgs,
    },
    Get {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        message_id: String,
    },
    Mget {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long = "message-ids", value_delimiter = ',', required = true)]
        message_ids: Vec<String>,
        #[arg(long)]
        user_id_type: Option<String>,
    },
    Search {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        query: String,
        #[arg(long)]
        chat_id: Option<String>,
        #[arg(long)]
        sender_id: Option<String>,
        #[command(flatten)]
        time: TimeArgs,
        #[command(flatten)]
        page: PageArgs,
    },
}

#[derive(Subcommand)]
pub enum ThreadsCmd {
    List {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        container_id: String,
        #[command(flatten)]
        time: TimeArgs,
        #[command(flatten)]
        page: PageArgs,
    },
}

pub(super) async fn execute_chats(c: &Client, cmd: &ChatsCmd) -> Result {
    match cmd {
        ChatsCmd::List { scope, page } => {
            let q = json!({"action":"list_chats","page_size":page.page_size,"page_token":page.page_token});
            read_call(c, scope, q).await
        }
        ChatsCmd::Get { scope, chat_id } => {
            read_call(c, scope, json!({"action":"get_chat","chat_id":chat_id})).await
        }
        ChatsCmd::Search {
            scope,
            query,
            user_id_type,
            page,
        } => {
            let q = json!({"action":"search_chats","query":query,"user_id_type":user_id_type,"page_size":page.page_size,"page_token":page.page_token});
            read_call(c, scope, q).await
        }
        ChatsCmd::Members {
            scope,
            chat_id,
            member_id_type,
            page,
        } => {
            let q = json!({"action":"list_chat_members","chat_id":chat_id,"member_id_type":member_id_type,"page_size":page.page_size,"page_token":page.page_token});
            read_call(c, scope, q).await
        }
    }
}

pub(super) async fn execute_messages(c: &Client, cmd: &MessagesCmd) -> Result {
    match cmd {
        MessagesCmd::List {
            scope,
            container_type,
            container_id,
            time,
            page,
        } => {
            let q = json!({"action":"list_messages","container_id_type":container_type,"container_id":container_id,"start_time":time.start_time,"end_time":time.end_time,"page_size":page.page_size,"page_token":page.page_token});
            read_call(c, scope, q).await
        }
        MessagesCmd::Get { scope, message_id } => {
            let q = json!({"action":"get_message","message_id":message_id});
            read_call(c, scope, q).await
        }
        MessagesCmd::Mget {
            scope,
            message_ids,
            user_id_type,
        } => {
            let q = json!({"action":"batch_get_messages","message_ids":message_ids,"user_id_type":user_id_type});
            read_call(c, scope, q).await
        }
        MessagesCmd::Search {
            scope,
            query,
            chat_id,
            sender_id,
            time,
            page,
        } => {
            let q = json!({"action":"search_messages","query":query,"chat_id":chat_id,"sender_id":sender_id,"start_time":time.start_time,"end_time":time.end_time,"page_size":page.page_size,"page_token":page.page_token});
            read_call(c, scope, q).await
        }
    }
}

pub(super) async fn execute_threads(c: &Client, cmd: &ThreadsCmd) -> Result {
    let ThreadsCmd::List {
        scope,
        container_id,
        time,
        page,
    } = cmd;
    let q = json!({"action":"list_threads","container_id":container_id,"start_time":time.start_time,"end_time":time.end_time,"page_size":page.page_size,"page_token":page.page_token});
    read_call(c, scope, q).await
}

#[cfg(test)]
mod tests {
    use crate::Cli;
    use clap::Parser;

    #[test]
    fn parses_feishu_im_read_subcommands() {
        for argv in [
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "chats",
                "list",
                "--page-size",
                "20",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "chats",
                "get",
                "--chat-id",
                "oc_mock",
            ],
            vec![
                "workshop", "channel", "feishu", "im", "chats", "search", "--query", "release",
                "--as", "user",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "chats",
                "members",
                "--chat-id",
                "oc_mock",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "messages",
                "list",
                "--container-id",
                "oc_mock",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "messages",
                "get",
                "--message-id",
                "om_mock",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "messages",
                "mget",
                "--message-ids",
                "om_a,om_b",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "messages",
                "search",
                "--query",
                "deploy",
                "--chat-id",
                "oc_mock",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "threads",
                "list",
                "--container-id",
                "omt_mock",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "resources",
                "download",
                "--message-id",
                "om_mock",
                "--file-key",
                "file_k",
                "--resource-type",
                "file",
                "--out",
                "downloads/a.bin",
            ],
        ] {
            Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("failed {argv:?}: {e}"));
        }
    }

    #[test]
    fn parses_feishu_im_write_subcommands() {
        for argv in [
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "send",
                "--channel",
                "ops",
                "--chat-id",
                "oc_mock",
                "--text",
                "hi",
                "--idempotency-key",
                "k1",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "send",
                "--chat-id",
                "oc_mock",
                "--post",
                "{\"zh_cn\":{\"title\":\"T\"}}",
                "--as",
                "user",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "reply",
                "--message-id",
                "om_mock",
                "--in-thread",
                "--markdown",
                "**ok**",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "reply",
                "--reply-to",
                "om_mock",
                "--card",
                "{\"schema\":\"2.0\"}",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "edit",
                "--message-id",
                "om_mock",
                "--text",
                "updated",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "edit",
                "--message-id",
                "om_mock",
                "--card",
                "{\"schema\":\"2.0\"}",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "react",
                "add",
                "--message-id",
                "om_mock",
                "--emoji-type",
                "THUMBSUP",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "react",
                "remove",
                "--message-id",
                "om_mock",
                "--reaction-id",
                "or_mock",
            ],
            vec![
                "workshop",
                "channel",
                "feishu",
                "im",
                "resources",
                "upload",
                "--kind",
                "file",
                "--file",
                "note.txt",
            ],
        ] {
            Cli::try_parse_from(&argv).unwrap_or_else(|e| panic!("failed {argv:?}: {e}"));
        }
        assert!(
            Cli::try_parse_from([
                "workshop",
                "channel",
                "feishu",
                "im",
                "send",
                "--chat-id",
                "oc_mock",
                "--text",
                "hi",
                "--as",
                "invalid",
            ])
            .is_err()
        );
    }
}
