use super::*;

#[derive(Subcommand)]
pub enum Alert {
    List {
        #[arg(long, value_parser = ["firing", "resolved", "all"])]
        state: Option<String>,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        cursor: Option<String>,
    },
    Show {
        id: Uuid,
    },
    Resolve {
        id: Uuid,
        #[arg(long, allow_hyphen_values = true)]
        reason: Option<String>,
    },
}

pub async fn execute(c: &Client, command: &Alert) -> Result {
    match command {
        Alert::List {
            state,
            kind,
            limit,
            cursor,
        } => {
            let mut params = Vec::new();
            if let Some(v) = state {
                params.push(format!("state={v}"));
            }
            if let Some(v) = kind {
                params.push(format!("kind={v}"));
            }
            if let Some(v) = limit {
                params.push(format!("limit={v}"));
            }
            if let Some(v) = cursor {
                params.push(format!("cursor={v}"));
            }
            let query = if params.is_empty() {
                String::new()
            } else {
                format!("?{}", params.join("&"))
            };
            c.get(&format!("alerts{query}")).await
        }
        Alert::Show { id } => c.get(&format!("alerts/{id}")).await,
        Alert::Resolve { id, reason } => {
            let body = match reason {
                Some(r) => json!({ "reason": r }),
                None => json!({}),
            };
            c.post(&format!("alerts/{id}/resolve"), body).await
        }
    }
}
