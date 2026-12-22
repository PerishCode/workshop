use super::*;

const OS_SAFETY: &str = "OS safety: never probe stateful OS admin tools with --help or invoke OS management commands that can have write side effects (sfltool, tccutil, launchctl bootout/disable/remove, security delete/add/remove, pfctl, dscl, diskutil, defaults write/delete); inspect usage via man <cmd> or source/docs instead, and never pass --help blindly to stateful OS CLIs.";

fn watch_context(target: &str, interval: u64, max_checks: u32, prompt: &str) -> String {
    format!(
        "Read-only PR/CI watcher for {target}. Check every {interval}s for at most {max_checks} checks. Stop on green, deterministic failure, actionable review comment, or limit. Submit one compact handoff material and wake the leader. {OS_SAFETY}\n\n{prompt}"
    )
}

fn single_context(prompt: &str) -> String {
    format!(
        "Read-only scout. Do not edit files, create worktrees, or send external messages. Investigate and report concise findings. {OS_SAFETY}\n\n{prompt}"
    )
}

fn agent_context() -> String {
    format!(
        "Read-only investigation only. {OS_SAFETY} Submit findings with task submit --wake for leader verification, settlement and retirement."
    )
}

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
    #[arg(long = "target", conflicts_with = "watch_pr")]
    pub targets: Vec<String>,
    #[arg(long, alias = "watch-ci", conflicts_with = "targets")]
    pub watch_pr: Option<String>,
    #[arg(long, default_value_t = 60)]
    pub interval: u64,
    #[arg(long, default_value_t = 20)]
    pub max_checks: u32,
}

pub async fn execute(c: &Client, args: &Scout) -> Result {
    let group = super::super::group::resolve_group(c, &args.group).await?;
    let special = args.watch_pr.is_some() || args.targets.len() >= 2;
    let prompt = if special
        && args.prompt.is_none()
        && args.prompt_file.is_none()
        && args.from_material.is_none()
    {
        String::new()
    } else {
        resolve_text_or_material(
            c,
            group,
            args.prompt.as_deref(),
            args.prompt_file.as_deref(),
            args.from_material.as_deref(),
            "prompt",
        )
        .await?
    };
    if args.watch_pr.is_some() {
        let interval = args.interval.clamp(15, 600);
        let max_checks = args.max_checks.clamp(1, 60);
        let context = watch_context(
            args.watch_pr.as_deref().unwrap_or_default(),
            interval,
            max_checks,
            &prompt,
        );
        return spawn(c, group, args, context).await;
    }
    if args.targets.len() >= 2 {
        let response = c
            .post(
                &format!("groups/{group}/scouts/fanout"),
                json!({"title": args.title, "prompt": prompt, "targets": args.targets, "cwd": args.cwd, "timeout_secs": 600}),
            )
            .await?;
        return Ok(response);
    }
    let context = single_context(&prompt);
    let spawned = c.post(&format!("groups/{group}/agents"), json!({"name":format!("scout-{}", Uuid::new_v4().simple()),"template":"pi-light","context":agent_context(),"cwd":args.cwd,"worktree":false,"task_kind":"investigate","tags":["scout","read-only"]})).await?;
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

async fn spawn(c: &Client, group: Uuid, args: &Scout, context: String) -> Result {
    let spawned = c.post(&format!("groups/{group}/agents"), json!({"name":format!("scout-{}", Uuid::new_v4().simple()),"template":"pi-light","context":agent_context(),"cwd":args.cwd,"worktree":false,"task_kind":"investigate","tags":["scout","read-only","watch-pr"]})).await?;
    let agent = spawned["agent"]["id"]
        .as_str()
        .ok_or("scout response missing agent id")?
        .parse::<Uuid>()?;
    let task = c.post(&format!("groups/{group}/tasks"), json!({"kind":"investigate","assignee_agent_id":agent,"title":args.title,"summary":context,"wake":true})).await?;
    Ok(json!({"scout_agent_id":agent,"task_id":task["task"]["id"]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_guardrail(text: &str) {
        assert!(text.contains("sfltool"));
        assert!(text.contains("tccutil"));
        assert!(text.contains("man <cmd>"));
        assert!(text.contains("never pass --help blindly"));
    }

    #[test]
    fn scout_prompts_include_os_safety_guardrail() {
        assert_guardrail(&single_context("inspect logs"));
        assert_guardrail(&watch_context("owner/repo#42", 60, 10, "poll"));
        assert_guardrail(&agent_context());
    }
}
