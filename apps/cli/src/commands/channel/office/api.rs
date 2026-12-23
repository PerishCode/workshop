use super::Actor;
use crate::commands::channel::{Target, broker, resolve_optional};
use crate::commands::{Client, Result};
use clap::Args;
use serde_json::{Map, Value, json};

#[derive(Args)]
pub struct Api {
    #[command(flatten)]
    pub target: Target,
    #[arg(long = "as", value_enum, default_value_t = Actor::Bot)]
    pub actor: Actor,
    #[arg(long, value_enum)]
    pub method: broker::Method,
    #[arg(long)]
    pub path: String,
    #[arg(long = "query", value_name = "K=V")]
    pub query: Vec<String>,
    #[arg(long, conflicts_with = "body_file")]
    pub body: Option<String>,
    #[arg(long, conflicts_with = "body")]
    pub body_file: Option<String>,
    #[arg(long)]
    pub idempotency_key: Option<String>,
    #[arg(long = "scope", value_name = "SCOPE")]
    pub scopes: Vec<String>,
    #[arg(long)]
    pub reason: Option<String>,
}

pub async fn execute(c: &Client, cmd: &Api) -> Result {
    let id = resolve_optional(c, &cmd.target).await?;
    let pairs = broker::parse_query(&cmd.query)?;
    let parsed_body = broker::parse_body(cmd.body.as_deref(), cmd.body_file.as_deref())?;
    let mut map = Map::new();
    map.insert("method".into(), json!(cmd.method.wire()));
    map.insert("path".into(), json!(cmd.path));
    map.insert("actor_kind".into(), json!(cmd.actor.wire()));
    map.insert("raw_api".into(), json!(true));
    if !pairs.is_empty() {
        map.insert("query".into(), json!(pairs));
    }
    if let Some(val) = parsed_body {
        map.insert("body".into(), val);
    }
    if let Some(ref key) = cmd.idempotency_key {
        map.insert("idempotency_key".into(), json!(key));
    }
    if let Some(ref text) = cmd.reason {
        map.insert("reason".into(), json!(text));
    }
    if !cmd.scopes.is_empty() {
        map.insert("granted_scopes".into(), json!(cmd.scopes));
    }
    c.post(&format!("channels/{id}/broker"), Value::Object(map))
        .await
}

#[cfg(test)]
mod tests {
    use crate::Cli;
    use clap::Parser;

    #[test]
    fn feishu_subcommands_and_broker_audits_parse() {
        let cases: &[&[&str]] = &[
            &[
                "workshop",
                "channel",
                "feishu",
                "docs",
                "get",
                "--channel",
                "ch1",
                "--document-id",
                "doc_123",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "docs",
                "fetch-markdown",
                "--as",
                "user",
                "--document-id",
                "doc_123",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "docs",
                "append",
                "--document-id",
                "doc_123",
                "--block-id",
                "blk_1",
                "--markdown",
                "# Title",
            ],
            &["workshop", "channel", "feishu", "wiki", "spaces"],
            &[
                "workshop", "channel", "feishu", "wiki", "node", "--token", "wik_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "wiki",
                "nodes",
                "--space-id",
                "sp_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "wiki",
                "create",
                "--space-id",
                "sp_1",
                "--title",
                "Spec",
            ],
            &["workshop", "channel", "feishu", "drive", "list"],
            &[
                "workshop",
                "channel",
                "feishu",
                "drive",
                "meta",
                "--doc-token",
                "doc_1",
                "--doc-type",
                "docx",
            ],
            &[
                "workshop", "channel", "feishu", "drive", "mkdir", "--name", "Docs",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "drive",
                "upload",
                "--file",
                "a.txt",
                "--parent-node",
                "fld_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "drive",
                "download",
                "--file-token",
                "f_1",
                "--out",
                "out.bin",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "drive",
                "permissions-list",
                "--token",
                "doc_1",
                "--type",
                "docx",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "drive",
                "permissions-add",
                "--token",
                "doc_1",
                "--type",
                "docx",
                "--member-type",
                "openid",
                "--member-id",
                "usr_1",
                "--perm",
                "view",
            ],
            &[
                "workshop", "channel", "feishu", "contact", "search", "--query", "alice",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "contact",
                "get",
                "--user-id",
                "usr_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "sheets",
                "info",
                "--spreadsheet-token",
                "sht_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "sheets",
                "read",
                "--spreadsheet-token",
                "sht_1",
                "--range",
                "Sheet1!A1:B2",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "sheets",
                "write",
                "--spreadsheet-token",
                "sht_1",
                "--range",
                "Sheet1!A1:B1",
                "--values-json",
                "[[\"a\",\"b\"]]",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "bitable",
                "tables",
                "--app-token",
                "app_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "bitable",
                "records",
                "--app-token",
                "app_1",
                "--table-id",
                "tbl_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "bitable",
                "create",
                "--app-token",
                "app_1",
                "--table-id",
                "tbl_1",
                "--fields-json",
                "{\"name\":\"ok\"}",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "bitable",
                "update",
                "--app-token",
                "app_1",
                "--table-id",
                "tbl_1",
                "--record-id",
                "rec_1",
                "--fields-json",
                "{\"name\":\"done\"}",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "calendar",
                "agenda",
                "--start-time",
                "1700000000",
                "--end-time",
                "1700086400",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "calendar",
                "freebusy",
                "--time-min",
                "2026-01-01T00:00:00Z",
                "--time-max",
                "2026-01-02T00:00:00Z",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "task",
                "list",
                "--completed",
                "false",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "task",
                "get",
                "--task-guid",
                "tsk_1",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "task",
                "create",
                "--summary",
                "Ship docs",
            ],
            &[
                "workshop",
                "channel",
                "feishu",
                "approval",
                "get",
                "--approval-code",
                "apr_1",
            ],
            &["workshop", "channel", "feishu", "approval", "list"],
            &[
                "workshop",
                "channel",
                "feishu",
                "api",
                "--as",
                "user",
                "--method",
                "GET",
                "--path",
                "/open-apis/calendar/v4/calendars",
            ],
            &[
                "workshop", "channel", "broker", "audits", "ch1", "--limit", "10",
            ],
            &[
                "workshop",
                "channel",
                "broker",
                "call",
                "ch1",
                "--as",
                "user",
                "--method",
                "GET",
                "--path",
                "/open-apis/task/v2/tasks",
            ],
        ];
        for argv in cases {
            assert!(
                Cli::try_parse_from(*argv).is_ok(),
                "failed to parse: {argv:?}"
            );
        }
    }
}
