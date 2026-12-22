use super::*;

#[derive(Subcommand)]
pub enum Checkout {
    List {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
    },
    Open {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "item-id", value_name = "ID|KEY")]
        item: Option<String>,
        #[arg(long)]
        repo_root: Option<PathBuf>,
        #[arg(long)]
        base_branch: Option<String>,
        #[arg(long)]
        branch: Option<String>,
        #[arg(long)]
        target: Option<String>,
        #[arg(
            long,
            alias = "owner-agent-id",
            env = "WORKSHOP_AGENT_ID",
            value_name = "NAME|UUID"
        )]
        owner: Option<String>,
    },
    Finish {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, alias = "id")]
        checkout: Uuid,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        retain: bool,
    },
}

pub async fn execute_checkout(c: &Client, ch: &Checkout) -> Result {
    match ch {
        Checkout::List { group } => c.get(&format!("groups/{group}/checkouts")).await,
        Checkout::Open {
            group,
            item,
            repo_root,
            base_branch,
            branch,
            target,
            owner,
        } => {
            let item_id = match item.as_deref() {
                Some(raw) => Some(resolve_item(c, *group, raw).await?),
                None => None,
            };
            let owner_agent_id = resolve_opt_agent(c, *group, owner.as_deref()).await?;
            let resolved_repo = repo_root
                .as_ref()
                .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()));
            let body = json!({
                "item_id": item_id,
                "repo_root": resolved_repo,
                "base_branch": base_branch,
                "branch": branch,
                "target": target,
                "owner_agent_id": owner_agent_id,
            });
            c.post(&format!("groups/{group}/checkouts"), body).await
        }
        Checkout::Finish {
            group,
            checkout,
            dry_run,
            retain,
        } => {
            let body = json!({"dry_run": dry_run, "retain": retain});
            c.post(&format!("groups/{group}/checkouts/{checkout}/finish"), body)
                .await
        }
    }
}
