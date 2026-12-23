use super::*;
use serde_json::Map;
mod broker;
mod circuit;
mod draft;
mod feishu;
mod im;
mod ingress;
mod office;
mod route;
mod rule;
pub use broker::Broker;
pub use circuit::Circuit;
pub use draft::{Draft, intake::Intake};
pub use feishu::Feishu;
pub use im::Im;
pub use ingress::{Chat, Ingress, Thread, Threads};
pub use office::Office;
pub use route::Route;
pub use rule::Rule;
#[derive(Args)]
pub struct Target {
    #[arg(value_name = "CHANNEL", conflicts_with = "channel")]
    pub target: Option<String>,
    #[arg(long, alias = "id", value_name = "NAME|UUID")]
    pub channel: Option<String>,
}
impl Target {
    pub fn raw(&self) -> Result<&str> {
        self.target
            .as_deref()
            .or(self.channel.as_deref())
            .ok_or_else(|| "missing channel (pass <CHANNEL> or --channel <NAME|UUID>)".into())
    }
}
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Kind {
    #[value(name = "feishu")]
    Feishu,
}
impl Kind {
    fn wire(self) -> &'static str {
        match self {
            Self::Feishu => "feishu",
        }
    }
}
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Mode {
    #[value(name = "ingress_only", alias = "ingress-only")]
    IngressOnly,
    #[value(name = "ingress_and_delivery", alias = "ingress-and-delivery")]
    IngressAndDelivery,
    #[value(name = "paused")]
    Paused,
}
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum ResumeMode {
    #[value(name = "ingress_only", alias = "ingress-only")]
    IngressOnly,
    #[value(name = "ingress_and_delivery", alias = "ingress-and-delivery")]
    IngressAndDelivery,
}
impl ResumeMode {
    fn wire(self) -> &'static str {
        match self {
            Self::IngressOnly => "ingress_only",
            Self::IngressAndDelivery => "ingress_and_delivery",
        }
    }
}
impl Mode {
    fn wire(self) -> &'static str {
        match self {
            Self::IngressOnly => "ingress_only",
            Self::IngressAndDelivery => "ingress_and_delivery",
            Self::Paused => "paused",
        }
    }
}
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Policy {
    #[value(name = "disabled")]
    Disabled,
    #[value(name = "secretary_only", alias = "secretary-only")]
    SecretaryOnly,
}
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum FooterMode {
    #[value(name = "auto")]
    Auto,
    #[value(name = "card_only", alias = "card-only")]
    CardOnly,
    #[value(name = "off")]
    Off,
}
impl FooterMode {
    fn wire(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::CardOnly => "card_only",
            Self::Off => "off",
        }
    }
}
impl Policy {
    fn wire(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::SecretaryOnly => "secretary_only",
        }
    }
}
#[derive(Subcommand)]
pub enum Channel {
    List {
        #[command(flatten)]
        page: group::PageArgs,
    },
    Show {
        #[command(flatten)]
        target: Target,
    },
    Create {
        #[arg(long)]
        name: String,
        #[arg(long, value_enum, default_value_t = Kind::Feishu)]
        kind: Kind,
        #[arg(long, value_enum, default_value_t = Mode::IngressOnly)]
        mode: Mode,
        #[arg(long, value_enum, default_value_t = Policy::Disabled)]
        delivery_policy: Policy,
        #[arg(long, value_enum)]
        footer_mode: Option<FooterMode>,
        #[arg(long)]
        preserve_periods: Option<bool>,
        #[arg(long)]
        app_id: Option<String>,
        #[arg(long)]
        bot_open_id: Option<String>,
        #[arg(long)]
        admin_open_id: Option<String>,
        #[arg(long)]
        alert_agent: Option<String>,
    },
    Onboard {
        #[command(flatten)]
        target: Target,
        #[arg(long = "ttl", alias = "ttl-secs")]
        ttl_secs: Option<u64>,
        #[arg(long, allow_hyphen_values = true)]
        title: Option<String>,
    },
    Pause {
        #[command(flatten)]
        target: Target,
    },
    Resume {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_enum)]
        mode: Option<ResumeMode>,
    },
    Retire {
        #[command(flatten)]
        target: Target,
    },
    #[command(subcommand)]
    Route(Route),
    #[command(subcommand)]
    Circuit(Circuit),
    #[command(subcommand)]
    Rule(Rule),
    #[command(subcommand)]
    Ingress(Ingress),
    #[command(subcommand)]
    Chat(Chat),
    #[command(subcommand)]
    Thread(Thread),
    Threads(Threads),
    Update {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_enum)]
        mode: Option<Mode>,
        #[arg(long, value_enum)]
        delivery_policy: Option<Policy>,
        #[arg(long)]
        app_id: Option<String>,
        #[arg(long)]
        bot_open_id: Option<String>,
        #[arg(long)]
        admin_open_id: Option<String>,
        #[arg(long)]
        alert_agent: Option<String>,
        #[arg(long, value_enum)]
        footer_mode: Option<FooterMode>,
        #[arg(long)]
        preserve_periods: Option<bool>,
    },
    #[command(subcommand)]
    Im(Im),
    #[command(subcommand)]
    Draft(Draft),
    #[command(subcommand)]
    Intake(Intake),
    #[command(subcommand)]
    Office(Office),
    #[command(subcommand)]
    Broker(Broker),
    #[command(subcommand)]
    Feishu(Feishu),
}
fn is_retired(item: &Value) -> bool {
    !item["retired_at"].is_null() || item["status"].as_str() == Some("retired")
}
fn match_name(items: &[&Value], trimmed: &str) -> std::result::Result<Option<Uuid>, String> {
    let exact: Vec<Uuid> = items
        .iter()
        .filter(|item| item["name"].as_str() == Some(trimmed))
        .filter_map(|item| item["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    if exact.len() == 1 {
        return Ok(Some(exact[0]));
    }
    if exact.len() > 1 {
        return Err(format!("ambiguous channel name: {trimmed}"));
    }
    let matches: Vec<Uuid> = items
        .iter()
        .filter(|item| {
            item["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(trimmed))
        })
        .filter_map(|item| item["id"].as_str().and_then(|s| s.parse::<Uuid>().ok()))
        .collect();
    match matches.as_slice() {
        [id] => Ok(Some(*id)),
        [] => Ok(None),
        _ => Err(format!("ambiguous channel name: {trimmed}")),
    }
}
pub async fn resolve(c: &Client, value: &str) -> Result<Uuid> {
    let trimmed = value.trim();
    if let Ok(id) = trimmed.parse::<Uuid>() {
        return Ok(id);
    }
    let data = c.get("channels").await?;
    let items = data["channels"]
        .as_array()
        .ok_or("missing channels list in response")?;
    let active: Vec<&Value> = items.iter().filter(|item| !is_retired(item)).collect();
    if let Some(id) = match_name(&active, trimmed)? {
        return Ok(id);
    }
    let retired: Vec<&Value> = items.iter().filter(|item| is_retired(item)).collect();
    if let Some(id) = match_name(&retired, trimmed)? {
        return Ok(id);
    }
    Err(format!("channel not found: {trimmed}").into())
}
pub async fn resolve_target(c: &Client, target: &Target) -> Result<Uuid> {
    resolve(c, target.raw()?).await
}
fn unique_active(items: &[&Value], hint: &str) -> Result<Uuid> {
    match items {
        [only] => only["id"]
            .as_str()
            .and_then(|s| s.parse::<Uuid>().ok())
            .ok_or_else(|| "channel has invalid id".into()),
        [] => Err(format!("no unique active channel found, specify {hint}").into()),
        _ => Err(format!("multiple active channels found, specify {hint}").into()),
    }
}
pub async fn resolve_optional(c: &Client, target: &Target) -> Result<Uuid> {
    if let Some(raw) = target.target.as_deref().or(target.channel.as_deref()) {
        return resolve(c, raw).await;
    }
    if let Ok(default_ch) = std::env::var("WORKSHOP_DEFAULT_CHANNEL") {
        if !default_ch.trim().is_empty() {
            return resolve(c, &default_ch).await;
        }
    }
    let data = c.get("channels").await?;
    let items = data["channels"]
        .as_array()
        .ok_or("missing channels list in response")?;
    let feishu: Vec<&Value> = items
        .iter()
        .filter(|row| row["kind"] == "feishu" && !is_retired(row))
        .collect();
    let delivery: Vec<&Value> = feishu
        .iter()
        .copied()
        .filter(|row| row["mode"] == "ingress_and_delivery")
        .collect();
    if delivery.len() == 1 {
        return unique_active(&delivery, "--channel");
    }
    unique_active(&feishu, "--channel")
}
fn create_body(
    name: &str,
    kind: Kind,
    mode: Mode,
    delivery_policy: Policy,
    app_id: Option<&str>,
    bot_open_id: Option<&str>,
    admin_open_id: Option<&str>,
    alert_agent: Option<&str>,
    footer_mode: Option<FooterMode>,
    preserve_periods: Option<bool>,
) -> Value {
    let mut body = Map::new();
    body.insert("name".into(), json!(name));
    body.insert("kind".into(), json!(kind.wire()));
    body.insert("mode".into(), json!(mode.wire()));
    body.insert("delivery_policy".into(), json!(delivery_policy.wire()));
    if let Some(v) = footer_mode {
        body.insert("footer_mode".into(), json!(v.wire()));
    }
    if let Some(v) = preserve_periods {
        body.insert("preserve_periods".into(), json!(v));
    }
    if let Some(v) = app_id {
        body.insert("app_id".into(), json!(v));
    }
    if let Some(v) = bot_open_id {
        body.insert("bot_open_id".into(), json!(v));
    }
    if let Some(v) = admin_open_id {
        body.insert("admin_open_id".into(), json!(v));
    }
    if let Some(v) = alert_agent {
        body.insert("alert_agent".into(), json!(v));
    }
    Value::Object(body)
}
fn onboard_body(ttl_secs: Option<u64>, title: Option<&str>) -> Value {
    let mut body = Map::new();
    if let Some(v) = ttl_secs {
        body.insert("ttl_secs".into(), json!(v));
    }
    if let Some(v) = title {
        body.insert("title".into(), json!(v));
    }
    Value::Object(body)
}
pub async fn execute(c: &Client, cmd: &Channel) -> Result {
    match cmd {
        Channel::List { page } => c.get(&page.path("channels", Vec::new())).await,
        Channel::Show { target } => {
            let id = resolve_target(c, target).await?;
            c.get(&format!("channels/{id}")).await
        }
        Channel::Create {
            name,
            kind,
            mode,
            delivery_policy,
            footer_mode,
            preserve_periods,
            app_id,
            bot_open_id,
            admin_open_id,
            alert_agent,
        } => {
            let body = create_body(
                name,
                *kind,
                *mode,
                *delivery_policy,
                app_id.as_deref(),
                bot_open_id.as_deref(),
                admin_open_id.as_deref(),
                alert_agent.as_deref(),
                *footer_mode,
                *preserve_periods,
            );
            c.post("channels", body).await
        }
        Channel::Onboard {
            target,
            ttl_secs,
            title,
        } => {
            let id = resolve_target(c, target).await?;
            let body = onboard_body(*ttl_secs, title.as_deref());
            c.post(&format!("channels/{id}/onboard"), body).await
        }
        Channel::Pause { target } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/pause"), json!({})).await
        }
        Channel::Resume { target, mode } => {
            let id = resolve_target(c, target).await?;
            let mut body = Map::new();
            if let Some(value) = mode {
                body.insert("mode".into(), json!(value.wire()));
            }
            c.post(&format!("channels/{id}/resume"), Value::Object(body))
                .await
        }
        Channel::Retire { target } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/retire"), json!({})).await
        }
        Channel::Route(r) => route::execute(c, r).await,
        Channel::Circuit(b) => circuit::execute(c, b).await,
        Channel::Rule(r) => rule::execute(c, r).await,
        Channel::Ingress(i) => ingress::execute(c, i).await,
        Channel::Chat(chat) => ingress::execute_chat(c, chat).await,
        Channel::Thread(t) => ingress::execute_thread(c, t).await,
        Channel::Threads(t) => ingress::execute_threads(c, t).await,
        Channel::Update {
            target,
            mode,
            delivery_policy,
            app_id,
            bot_open_id,
            admin_open_id,
            alert_agent,
            footer_mode,
            preserve_periods,
        } => {
            let id = resolve_target(c, target).await?;
            let mut b = Map::new();
            if let Some(v) = mode {
                b.insert("mode".into(), json!(v.wire()));
            }
            if let Some(v) = delivery_policy {
                b.insert("delivery_policy".into(), json!(v.wire()));
            }
            if let Some(v) = app_id {
                b.insert("app_id".into(), json!(v));
            }
            if let Some(v) = bot_open_id {
                b.insert("bot_open_id".into(), json!(v));
            }
            if let Some(v) = admin_open_id {
                b.insert("admin_open_id".into(), json!(v));
            }
            if let Some(v) = alert_agent {
                b.insert("alert_agent".into(), json!(v));
            }
            if let Some(v) = footer_mode {
                b.insert("footer_mode".into(), json!(v.wire()));
            }
            if let Some(v) = preserve_periods {
                b.insert("preserve_periods".into(), json!(v));
            }
            c.patch(&format!("channels/{id}"), Value::Object(b)).await
        }
        Channel::Im(i) => im::execute(c, i).await,
        Channel::Draft(i) => draft::execute(c, i).await,
        Channel::Intake(i) => draft::intake::execute(c, i).await,
        Channel::Office(o) => office::execute(c, o).await,
        Channel::Broker(b) => broker::execute(c, b).await,
        Channel::Feishu(f) => feishu::execute(c, f).await,
    }
}
#[cfg(test)]
mod tests {
    use crate::Cli;
    use clap::CommandFactory;
    #[test]
    fn cli_command_tree_is_valid() {
        Cli::command().debug_assert();
    }
}
