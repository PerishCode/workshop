use super::super::{Client, Result};
use super::flow::{Dispatch, Dispatchkind, execute_dispatch};
use clap::Args;
use serde_json::Value;
use std::path::PathBuf;

#[derive(Args)]
pub struct Integrate {
    #[arg(long, env = "WORKSHOP_GROUP_ID", value_name = "NAME|UUID")]
    pub group: String,
    #[arg(long, required_unless_present = "commit", conflicts_with = "commit")]
    pub branch: Option<String>,
    #[arg(long, required_unless_present = "branch", conflicts_with = "branch")]
    pub commit: Option<String>,
    #[arg(long, default_value = "main")]
    pub target: String,
    #[arg(long)]
    pub name: Option<String>,
    #[arg(long, default_value = "agy-standard")]
    pub template: String,
    #[arg(long)]
    pub repo_root: Option<PathBuf>,
    #[arg(long, alias = "item-id", value_name = "KEY|UUID")]
    pub item: Option<String>,
    #[arg(long = "gates", value_name = "CMD", num_args = 1..)]
    pub gates: Vec<String>,
    #[arg(long)]
    pub install: bool,
    #[arg(long)]
    pub push: bool,
    #[arg(long)]
    pub no_wake: bool,
}

fn short_source(args: &Integrate) -> String {
    args.commit
        .as_deref()
        .or(args.branch.as_deref())
        .unwrap_or("source")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(12)
        .collect()
}

fn gate_list(args: &Integrate) -> Vec<String> {
    if args.gates.is_empty() {
        return [
            "pnpm format",
            "pnpm guard",
            "cargo test --workspace",
            "workshop publish --dry-run --source . --json",
        ]
        .into_iter()
        .map(String::from)
        .collect();
    }
    args.gates
        .iter()
        .flat_map(|gate| gate.split(','))
        .map(str::trim)
        .filter(|gate| !gate.is_empty())
        .map(String::from)
        .collect()
}

fn validate_template(template: &str) -> Result {
    if template == "agy-neon-standard" {
        return Err("agy-neon-standard is reserved for non-leaf seats".into());
    }
    Ok(Value::Null)
}

fn prompt(args: &Integrate, branch: &str, gates: &[String]) -> String {
    let source = args
        .branch
        .as_deref()
        .map(|value| format!("branch `{value}`"))
        .or_else(|| {
            args.commit
                .as_deref()
                .map(|value| format!("commit `{value}`"))
        })
        .unwrap_or_else(|| "the requested source".into());
    let gate_text = gates
        .iter()
        .map(|gate| format!("- `{gate}`"))
        .collect::<Vec<_>>()
        .join("\n");
    let push_instruction = if args.push {
        format!(
            "Push the rebased HEAD to `origin/{}` and fast-forward-sync the primary checkout with `git merge --ff-only`.",
            args.target
        )
    } else {
        "Do NOT push or modify the primary checkout.".into()
    };
    let install_instruction = if args.install {
        "Run `pnpm -C tools/install start` after the fast-forward sync."
    } else {
        "Do NOT run `pnpm -C tools/install start`."
    };
    format!(
        "Integration leaf for {source}. Work in the isolated checkout on `{branch}`. Fetch refs, rebase the source onto `origin/{target}`, then run every gate below and report exact results. {push_instruction} {install_instruction} NEVER run `workshop daemon upgrade`.\n\nGates:\n{gate_text}",
        target = args.target,
    )
}

pub async fn execute_integrate(c: &Client, args: &Integrate) -> Result {
    validate_template(&args.template)?;
    let group = super::super::group::resolve_group(c, &args.group).await?;
    let source = short_source(args);
    let name = args
        .name
        .clone()
        .unwrap_or_else(|| format!("integrate-{source}"));
    let integration_branch = format!("workshop/integrate/{name}");
    let gates = gate_list(args);
    let prompt = prompt(args, &integration_branch, &gates);
    let kind = (args.push || args.install).then_some(Dispatchkind::Implement);
    let dispatch = Dispatch {
        group,
        name,
        template: Some(args.template.clone()),
        model: None,
        tier_reason: None,
        branch: Some(integration_branch),
        title: format!("Integrate {} onto {}", source, args.target),
        item: args.item.clone(),
        repo_root: args.repo_root.clone(),
        base_branch: Some(args.target.clone()),
        kind: kind.unwrap_or(Dispatchkind::Verify),
        tags: vec!["integration".into(), "gate".into()],
        steps: vec!["Fetch and rebase".into(), "Run integration gates".into()],
        summary: Some(prompt.clone()),
        summary_file: None,
        brief: Some(prompt),
        brief_file: None,
        no_worktree: false,
        no_wake: args.no_wake,
    };
    execute_dispatch(c, &dispatch).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn rejects_reserved_template() {
        assert!(validate_template("agy-neon-standard").is_err());
        assert!(validate_template("agy-standard").is_ok());
    }

    #[test]
    fn parses_all_flags_and_requires_source() {
        let id = "00000000-0000-0000-0000-000000000001";
        let parsed = crate::Cli::try_parse_from([
            "workshop",
            "integrate",
            "--group",
            id,
            "--branch",
            "feature/x",
            "--target",
            "develop",
            "--name",
            "merge-train",
            "--template",
            "agy-light",
            "--repo-root",
            ".",
            "--item",
            "P-98",
            "--gates",
            "pnpm guard,cargo test",
            "--install",
            "--push",
            "--no-wake",
        ])
        .unwrap();
        assert!(matches!(parsed.cmd, crate::Action::Integrate(_)));
        assert!(crate::Cli::try_parse_from(["workshop", "integrate", "--group", id]).is_err());
        assert!(
            crate::Cli::try_parse_from([
                "workshop",
                "integrate",
                "--group",
                id,
                "--branch",
                "x",
                "--commit",
                "abc"
            ])
            .is_err()
        );
    }

    #[test]
    fn splits_gate_lists() {
        let args = Integrate {
            group: "g".into(),
            branch: Some("feature/x".into()),
            commit: None,
            target: "main".into(),
            name: None,
            template: "agy-standard".into(),
            repo_root: None,
            item: None,
            gates: vec!["pnpm guard,cargo test".into(), "pnpm format".into()],
            install: false,
            push: false,
            no_wake: false,
        };
        assert_eq!(
            gate_list(&args),
            ["pnpm guard", "cargo test", "pnpm format"]
        );
    }

    #[test]
    fn prompt_states_push_and_install_modes() {
        let mut args = Integrate {
            group: "g".into(),
            branch: Some("feature/x".into()),
            commit: None,
            target: "main".into(),
            name: None,
            template: "agy-standard".into(),
            repo_root: None,
            item: None,
            gates: Vec::new(),
            install: false,
            push: false,
            no_wake: false,
        };
        let prompt_without_actions = prompt(&args, "workshop/integrate/x", &[]);
        assert!(prompt_without_actions.contains("Do NOT push"));
        assert!(prompt_without_actions.contains("Do NOT run `pnpm -C tools/install start`"));
        assert!(prompt_without_actions.contains("NEVER run `workshop daemon upgrade`"));

        args.push = true;
        args.install = true;
        let prompt_with_actions = prompt(&args, "workshop/integrate/x", &[]);
        assert!(prompt_with_actions.contains("Push the rebased HEAD to `origin/main`"));
        assert!(prompt_with_actions.contains("git merge --ff-only"));
        assert!(prompt_with_actions.contains("Run `pnpm -C tools/install start`"));
        assert!(prompt_with_actions.contains("NEVER run `workshop daemon upgrade`"));
    }
}
