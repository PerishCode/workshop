use super::read::{
    ChatsCmd, MessagesCmd, ThreadsCmd, execute_chats, execute_messages, execute_threads,
};
use super::*;
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum ActorArg {
    #[default]
    Bot,
    User,
}

impl ActorArg {
    fn wire(self) -> &'static str {
        match self {
            Self::Bot => "bot",
            Self::User => "user",
        }
    }
}

#[derive(Args, Clone, Default)]
pub struct ScopeArgs {
    #[arg(long, alias = "id", value_name = "NAME|UUID")]
    pub channel: Option<String>,
    #[arg(long = "as", value_enum, default_value_t = ActorArg::Bot)]
    pub actor: ActorArg,
}

#[derive(Args, Clone, Default)]
pub struct SendOpts {
    #[arg(long)]
    pub idempotency_key: Option<String>,
    #[arg(long)]
    pub overwrite_ingress: Option<String>,
    #[arg(long)]
    pub footer: Option<String>,
    #[arg(long)]
    pub raw_text: bool,
    #[arg(long)]
    pub preserve_periods: Option<bool>,
}

#[derive(Args, Clone)]
pub struct PayloadArgs {
    #[arg(long)]
    pub text: Option<String>,
    #[arg(long)]
    pub msg_type: Option<String>,
    #[arg(long)]
    pub content: Option<String>,
    #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown_file", "post", "card", "card_file"])]
    pub markdown: Option<String>,
    #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown", "post", "card", "card_file"])]
    pub markdown_file: Option<String>,
    #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown", "markdown_file", "card", "card_file"])]
    pub post: Option<String>,
    #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown", "markdown_file", "post", "card_file"])]
    pub card: Option<String>,
    #[arg(long, conflicts_with_all = ["text", "msg_type", "content", "markdown", "markdown_file", "post", "card"])]
    pub card_file: Option<String>,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long, value_parser = ["digest", "decision", "diagnosis", "status"])]
    pub card_template: Option<String>,
    #[arg(long)]
    pub template_data: Option<String>,
    #[arg(long)]
    pub template_data_file: Option<String>,
}

#[derive(Subcommand)]
pub enum FeishuIm {
    #[command(subcommand)]
    Chats(ChatsCmd),
    #[command(subcommand)]
    Messages(MessagesCmd),
    #[command(subcommand)]
    Threads(ThreadsCmd),
    #[command(subcommand)]
    Resources(ResourcesCmd),
    Send {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, conflicts_with_all = ["chat_id", "open_id"])]
        receive_id_type: Option<String>,
        #[arg(long, conflicts_with_all = ["chat_id", "open_id"])]
        receive_id: Option<String>,
        #[arg(long, conflicts_with_all = ["receive_id_type", "receive_id", "open_id"])]
        chat_id: Option<String>,
        #[arg(long, conflicts_with_all = ["receive_id_type", "receive_id", "chat_id"])]
        open_id: Option<String>,
        #[command(flatten)]
        payload: PayloadArgs,
        #[command(flatten)]
        opts: SendOpts,
    },
    Reply {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, alias = "reply-to")]
        message_id: String,
        #[arg(long, alias = "reply-in-thread", default_value_t = false)]
        in_thread: bool,
        #[command(flatten)]
        payload: PayloadArgs,
        #[command(flatten)]
        opts: SendOpts,
    },
    Edit {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        message_id: String,
        #[command(flatten)]
        payload: PayloadArgs,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    #[command(subcommand)]
    React(ReactCmd),
}

#[derive(Subcommand)]
pub enum ResourcesCmd {
    Download {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        file_key: String,
        #[arg(long, default_value = "file", value_parser = ["image", "file"])]
        resource_type: String,
        #[arg(long)]
        out: Option<String>,
        #[arg(long, default_value_t = false)]
        allow_absolute: bool,
        #[arg(long)]
        expected_sha256: Option<String>,
    },
    Upload {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long, value_parser = ["image", "file"])]
        kind: String,
        #[arg(long)]
        file: String,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum ReactCmd {
    Add {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        emoji_type: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    Remove {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        message_id: String,
        #[arg(long)]
        reaction_id: String,
        #[arg(long)]
        idempotency_key: Option<String>,
    },
}

async fn resolve_scope(c: &Client, scope: &ScopeArgs) -> Result<Uuid> {
    let target = Target {
        target: None,
        channel: scope.channel.clone(),
    };
    resolve_optional(c, &target).await
}

pub(super) async fn read_call(c: &Client, scope: &ScopeArgs, query: Value) -> Result {
    let id = resolve_scope(c, scope).await?;
    c.post(
        &format!("channels/{id}/im/read"),
        json!({"query": query, "actor_kind": scope.actor.wire()}),
    )
    .await
}

fn deliver_payload(scope: &ScopeArgs, opts: &SendOpts, action: Value) -> Value {
    let mut body = json!({
        "idempotency_key": key(&opts.idempotency_key),
        "actor_kind": scope.actor.wire(),
        "identity_mode": scope.actor.wire(),
        "raw_text": opts.raw_text,
        "action": action,
    });
    if let Some(value) = &opts.footer {
        body["footer"] = json!(value);
    }
    if let Some(value) = opts.preserve_periods {
        body["preserve_periods"] = json!(value);
    }
    if let Some(value) = &opts.overwrite_ingress {
        body["overwrite_ingress"] = json!(value);
    }
    body
}

async fn send_action(
    c: &Client,
    scope: &ScopeArgs,
    idempotency_key: &Option<String>,
    action: Value,
) -> Result {
    let opts = SendOpts {
        idempotency_key: idempotency_key.clone(),
        ..SendOpts::default()
    };
    deliver_call(c, scope, deliver_payload(scope, &opts, action)).await
}

async fn deliver_call(c: &Client, scope: &ScopeArgs, body: Value) -> Result {
    let id = resolve_scope(c, scope).await?;
    c.post(&format!("channels/{id}/deliver"), body).await
}

fn payload_body(p: &PayloadArgs) -> Result<(String, String)> {
    if let Some(raw) = &p.post {
        return Ok(("post".into(), raw.clone()));
    }
    if let Some(raw) = &p.card {
        return Ok(("interactive".into(), raw.clone()));
    }
    if let Some(path) = &p.card_file {
        return Ok(("interactive".into(), fs::read_to_string(path)?));
    }
    message_body(
        &p.markdown,
        &p.markdown_file,
        &p.title,
        &p.text,
        &p.msg_type,
        &p.content,
        &p.card_template,
        &p.template_data,
        &p.template_data_file,
    )
}

pub async fn execute(c: &Client, cmd: &FeishuIm) -> Result {
    match cmd {
        FeishuIm::Chats(sub) => execute_chats(c, sub).await,
        FeishuIm::Messages(sub) => execute_messages(c, sub).await,
        FeishuIm::Threads(sub) => execute_threads(c, sub).await,
        FeishuIm::Resources(sub) => execute_resources(c, sub).await,
        FeishuIm::Send {
            scope,
            receive_id_type,
            receive_id,
            chat_id,
            open_id,
            payload,
            opts,
        } => {
            let (kind, target) = receive_target(chat_id, open_id, receive_id_type, receive_id)?;
            let (mt, ct) = payload_body(payload)?;
            let action = json!({"action":"send_message","receive_id_type":kind,"receive_id":target,"msg_type":mt,"content":ct});
            deliver_call(c, scope, deliver_payload(scope, opts, action)).await
        }
        FeishuIm::Reply {
            scope,
            message_id,
            in_thread,
            payload,
            opts,
        } => {
            let (mt, ct) = payload_body(payload)?;
            let action = json!({"action":"reply_message","message_id":message_id,"msg_type":mt,"content":ct,"reply_in_thread":in_thread});
            deliver_call(c, scope, deliver_payload(scope, opts, action)).await
        }
        FeishuIm::Edit {
            scope,
            message_id,
            payload,
            idempotency_key,
        } => {
            let (mt, ct) = payload_body(payload)?;
            let action = if payload.card.is_some() || payload.card_file.is_some() {
                json!({"action":"patch_card","message_id":message_id,"card":serde_json::from_str::<Value>(&ct)?})
            } else {
                json!({"action":"edit_message","message_id":message_id,"msg_type":mt,"content":ct})
            };
            send_action(c, scope, idempotency_key, action).await
        }
        FeishuIm::React(ReactCmd::Add {
            scope,
            message_id,
            emoji_type,
            idempotency_key,
        }) => {
            let action =
                json!({"action":"add_reaction","message_id":message_id,"emoji_type":emoji_type});
            send_action(c, scope, idempotency_key, action).await
        }
        FeishuIm::React(ReactCmd::Remove {
            scope,
            message_id,
            reaction_id,
            idempotency_key,
        }) => {
            let action = json!({"action":"delete_reaction","message_id":message_id,"reaction_id":reaction_id});
            send_action(c, scope, idempotency_key, action).await
        }
    }
}

async fn execute_download(
    c: &Client,
    scope: &ScopeArgs,
    message_id: &str,
    file_key: &str,
    resource_type: &str,
    out: Option<&str>,
    allow_absolute: bool,
    expected_sha256: Option<&str>,
) -> Result {
    let safe_path = match out {
        Some(raw) => Some(workshop_channel::validate_download_target(
            raw,
            None,
            allow_absolute,
        )?),
        None => None,
    };
    let q = json!({"action":"download_resource","message_id":message_id,"file_key":file_key,"resource_type":resource_type});
    let v = read_call(c, scope, q).await?;
    let data = v["data"]["data_base64"].as_str().ok_or("missing data")?;
    let bytes = B64.decode(data)?;
    let sha256 = workshop_channel::verify_download_bytes(&bytes, expected_sha256)?;
    let mut result =
        json!({"content_type":v["data"]["content_type"],"byte_len":bytes.len(),"sha256":sha256});
    if let Some(path) = safe_path {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, &bytes)?;
        result["saved_to"] = json!(path.to_string_lossy());
    }
    Ok(result)
}

async fn execute_resources(c: &Client, cmd: &ResourcesCmd) -> Result {
    match cmd {
        ResourcesCmd::Download {
            scope,
            message_id,
            file_key,
            resource_type,
            out,
            allow_absolute,
            expected_sha256,
        } => {
            execute_download(
                c,
                scope,
                message_id,
                file_key,
                resource_type,
                out.as_deref(),
                *allow_absolute,
                expected_sha256.as_deref(),
            )
            .await
        }
        ResourcesCmd::Upload {
            scope,
            kind,
            file,
            content_type,
            idempotency_key,
        } => {
            let bytes = fs::read(file)?;
            workshop_channel::validate_upload(&bytes)?;
            let name = Path::new(file)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(file);
            let ct = content_type
                .clone()
                .unwrap_or_else(|| "application/octet-stream".into());
            let action = json!({"action":"upload_media","kind":kind,"file_name":name,"content_type":ct,"data_base64":B64.encode(bytes)});
            send_action(c, scope, idempotency_key, action).await
        }
    }
}
