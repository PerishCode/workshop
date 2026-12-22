use super::*;

#[derive(Subcommand)]
pub enum Ingress {
    List {
        #[arg(long, value_name = "NAME|UUID")]
        channel: Option<String>,
        #[arg(long, value_name = "GROUP_ID")]
        group: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
    },
    Show {
        #[arg(value_name = "INGRESS_ID", conflicts_with = "ingress")]
        target: Option<Uuid>,
        #[arg(long, alias = "id", value_name = "UUID")]
        ingress: Option<Uuid>,
    },
}

async fn list(
    c: &Client,
    channel: Option<&str>,
    group: Option<&str>,
    limit: Option<usize>,
) -> Result {
    let mut query = Vec::new();
    if let Some(raw) = channel {
        let cid = resolve(c, raw).await?;
        query.push(format!("channel_id={cid}"));
    }
    if let Some(raw) = group {
        let gid = group::resolve_group(c, raw).await?;
        query.push(format!("group_id={gid}"));
    }
    if let Some(n) = limit {
        query.push(format!("limit={n}"));
    }
    if query.is_empty() {
        return c.get("channels/ingress").await;
    }
    let path = format!("channels/ingress?{}", query.join("&"));
    c.get(&path).await
}

pub async fn execute(c: &Client, cmd: &Ingress) -> Result {
    match cmd {
        Ingress::List {
            channel,
            group,
            limit,
        } => list(c, channel.as_deref(), group.as_deref(), *limit).await,
        Ingress::Show { target, ingress } => {
            let id = target
                .or(*ingress)
                .ok_or("missing ingress id (pass <INGRESS_ID> or --ingress <UUID>)")?;
            c.get(&format!("channels/ingress/{id}")).await
        }
    }
}
