use super::*;

#[derive(Args)]
pub struct Snapshot {
    #[arg(long, value_name = "NAME|UUID")]
    pub group: Option<String>,
}

pub async fn execute(c: &Client, args: &Snapshot) -> Result {
    let path = args.group.as_deref().map_or_else(
        || "secretary/snapshot".to_string(),
        |group| format!("secretary/snapshot?group={group}"),
    );
    c.get(&path).await
}
