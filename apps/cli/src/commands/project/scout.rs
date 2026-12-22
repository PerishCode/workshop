use super::*;

#[derive(Args)]
pub struct Scout {
    #[arg(long, env = "WORKSHOP_GROUP_ID", value_name = "NAME|UUID")]
    pub group: String,
    #[arg(long, allow_hyphen_values = true, conflicts_with_all = ["prompt_file", "from_material"])]
    pub prompt: Option<String>,
    #[arg(long, conflicts_with_all = ["prompt", "from_material"])]
    pub prompt_file: Option<PathBuf>,
    #[arg(long, conflicts_with_all = ["prompt", "prompt_file"])]
    pub from_material: Option<String>,
    #[arg(long, default_value = "scout")]
    pub title: String,
    #[arg(long)]
    pub cwd: Option<PathBuf>,
}

pub async fn execute(c: &Client, args: &Scout) -> Result {
    let group = super::super::group::resolve_group(c, &args.group).await?;
    let prompt = resolve_text_or_material(
        c,
        group,
        args.prompt.as_deref(),
        args.prompt_file.as_deref(),
        args.from_material.as_deref(),
        "prompt",
    )
    .await?;
    let context = format!(
        "Read-only scout. Do not edit files, create worktrees, or send external messages. Investigate and report concise findings.\n\n{prompt}"
    );
    let spawned = c.post(&format!("groups/{group}/agents"), json!({"name":format!("scout-{}", Uuid::new_v4().simple()),"template":"pi-light","context":"Read-only investigation only. Submit findings with task submit --wake for leader verification, settlement and retirement.","cwd":args.cwd,"worktree":false,"task_kind":"investigate","tags":["scout","read-only"]})).await?;
    let agent = spawned["agent"]["id"]
        .as_str()
        .ok_or("scout response missing agent id")?
        .parse::<Uuid>()?;
    let result = c.post(&format!("groups/{group}/tasks"), json!({"kind":"investigate","assignee_agent_id":agent,"title":args.title,"summary":context,"wake":true} )).await;
    let task = match result {
        Ok(task) => task,
        Err(err) => {
            let path = format!("groups/{group}/agents/{agent}/retire");
            let cleanup = c
                .post(&path, json!({"reason":"Scout assignment failed"}))
                .await
                .err();
            return Err(format!(
                "scout {agent} assignment failed: {err}, cleanup error {cleanup:?}"
            )
            .into());
        }
    };
    let tid = task["task"]["id"].as_str().ok_or("missing scout task id")?;
    Ok(json!({"scout_agent_id":agent,"task_id":tid}))
}
