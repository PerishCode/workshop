use super::*;

mod checkout;
mod flow;
mod integrate;
mod item;
pub(crate) mod scout;

pub use checkout::{Checkout, execute_checkout};
pub use flow::{Dispatch, Settle, execute_dispatch, execute_settle};
pub use integrate::{Integrate, execute_integrate};
pub use item::{Item, execute_item, resolve_item};
pub use scout::Scout;

#[derive(Subcommand)]
pub enum Projectrepo {
    List {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
    },
    Add {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long)]
        alias: String,
        #[arg(long)]
        repo_root: PathBuf,
        #[arg(long, alias = "default-branch", default_value = "main")]
        base_branch: String,
    },
    Remove {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long)]
        alias: String,
    },
}

#[derive(Subcommand)]
pub enum Project {
    #[command(visible_alias = "get")]
    Show {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
    },
    Update {
        #[arg(long, env = "WORKSHOP_GROUP_ID")]
        group: Uuid,
        #[arg(long, allow_hyphen_values = true)]
        title: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        summary: Option<String>,
    },
    #[command(subcommand)]
    Repo(Projectrepo),
}

fn strip_alias(repos: &mut Vec<Value>, alias: &str) {
    repos.retain(|item| {
        !item["alias"]
            .as_str()
            .is_some_and(|a| a.eq_ignore_ascii_case(alias))
    });
}

async fn execute_repo(c: &Client, r: &Projectrepo) -> Result {
    match r {
        Projectrepo::List { group } => {
            let reply = c.get(&format!("groups/{group}/project")).await?;
            Ok(json!({"repos": reply["project"]["repos"]}))
        }
        Projectrepo::Add {
            group,
            alias,
            repo_root,
            base_branch,
        } => {
            let current = c.get(&format!("groups/{group}/project")).await?;
            let mut repos = current["project"]["repos"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            strip_alias(&mut repos, alias);
            repos.push(json!({
                "alias": alias,
                "repo_root": repo_root,
                "default_branch": base_branch,
            }));
            c.patch(&format!("groups/{group}/project"), json!({"repos": repos}))
                .await
        }
        Projectrepo::Remove { group, alias } => {
            let current = c.get(&format!("groups/{group}/project")).await?;
            let mut repos = current["project"]["repos"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            strip_alias(&mut repos, alias);
            c.patch(&format!("groups/{group}/project"), json!({"repos": repos}))
                .await
        }
    }
}

pub async fn execute_project(c: &Client, p: &Project) -> Result {
    match p {
        Project::Show { group } => c.get(&format!("groups/{group}/project")).await,
        Project::Update {
            group,
            title,
            summary,
        } => {
            let mut body = serde_json::Map::new();
            if let Some(t) = title {
                body.insert("title".into(), json!(t));
            }
            if let Some(s) = summary {
                body.insert("summary".into(), json!(s));
            }
            c.patch(&format!("groups/{group}/project"), Value::Object(body))
                .await
        }
        Project::Repo(r) => execute_repo(c, r).await,
    }
}
