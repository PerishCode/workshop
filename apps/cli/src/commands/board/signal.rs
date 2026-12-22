use super::super::*;

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum SignalKindArg {
    Context,
    Tool,
    Gap,
    Friction,
}

impl SignalKindArg {
    fn wire(self) -> &'static str {
        match self {
            Self::Context => "context",
            Self::Tool => "tool",
            Self::Gap => "gap",
            Self::Friction => "friction",
        }
    }
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum SignalStatusArg {
    Open,
    Triaged,
    Dismissed,
}

impl SignalStatusArg {
    fn wire(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Triaged => "triaged",
            Self::Dismissed => "dismissed",
        }
    }
}

#[derive(Args)]
pub struct Report {
    #[arg(long, value_enum)]
    pub kind: SignalKindArg,
    #[arg(long)]
    pub title: String,
    #[arg(long, default_value = "")]
    pub detail: String,
    #[arg(long)]
    pub target: Option<String>,
}

#[derive(Subcommand)]
pub enum Signal {
    List {
        #[arg(long, value_enum)]
        status: Option<SignalStatusArg>,
        #[arg(long, value_enum)]
        kind: Option<SignalKindArg>,
        #[arg(long)]
        limit: Option<usize>,
    },
    Triage {
        #[arg(long)]
        id: Uuid,
        #[arg(long)]
        resolution: Option<String>,
        #[arg(long)]
        item: Option<Uuid>,
        #[arg(long)]
        external_ref: Option<String>,
    },
    Dismiss {
        #[arg(long)]
        id: Uuid,
        #[arg(long)]
        resolution: Option<String>,
    },
}

pub async fn execute_report(c: &Client, r: &Report) -> Result {
    let mut body = json!({
        "kind": r.kind.wire(),
        "title": r.title,
        "detail": r.detail,
    });
    if let Some(target) = &r.target {
        body["target"] = json!(target);
    }
    c.post("signals", body).await
}

pub async fn execute_signal(c: &Client, cmd: &Signal) -> Result {
    match cmd {
        Signal::List {
            status,
            kind,
            limit,
        } => {
            let mut params = Vec::new();
            if let Some(s) = status {
                params.push(format!("status={}", s.wire()));
            }
            if let Some(k) = kind {
                params.push(format!("kind={}", k.wire()));
            }
            if let Some(n) = limit {
                params.push(format!("limit={n}"));
            }
            let path = if params.is_empty() {
                "signals".to_string()
            } else {
                format!("signals?{}", params.join("&"))
            };
            c.get(&path).await
        }
        Signal::Triage {
            id,
            resolution,
            item,
            external_ref,
        } => {
            let mut body = json!({"status": "triaged"});
            if let Some(res) = resolution {
                body["resolution"] = json!(res);
            }
            if let Some(iid) = item {
                body["item_id"] = json!(iid);
            }
            if let Some(ext) = external_ref {
                body["external_ref"] = json!(ext);
            }
            c.patch(&format!("signals/{id}"), body).await
        }
        Signal::Dismiss { id, resolution } => {
            let mut body = json!({"status": "dismissed"});
            if let Some(res) = resolution {
                body["resolution"] = json!(res);
            }
            c.patch(&format!("signals/{id}"), body).await
        }
    }
}
