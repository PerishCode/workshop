use super::*;

pub const CHARTER_MAX_CHARS: usize = 2000;
pub const BYLAWS_MAX_CHARS: usize = 1500;
pub const SCOPE_MAX_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Charter {
    pub body: String,
    pub rev: u64,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl Default for Charter {
    fn default() -> Self {
        Self {
            body: default_charter_body().into(),
            rev: 1,
            updated_at: OffsetDateTime::now_utc(),
        }
    }
}

pub const SECRETARY_BOUNDARY: &str = "Secretary boundary (coordinate only, never execute): (1) Read summaries/snapshots and delegate deep log or source inspection to zero-subscription `workshop scout`; (2) Decide within authority and dispatch 100% of operational fixes, cluster/config changes, scripts, and implementation to L1 execution groups via `workshop secretary dispatch` without writing multi-hundred-line code specs; (3) Hard turn budget: <= 5 tool calls per turn (read -> decide -> dispatch -> stop immediately).";

pub fn default_charter_body() -> &'static str {
    "Treat the primary repository as read-only. Execute changes only in the assigned isolated worktree and clean it up when done. Coordinate strictly through the workshop CLI. Do not use harness-native subagent, swarm, workflow, timer, checklist, or interactive-question tools. Proceed directly on clear net-positive work. Escalate only resource blockers, unassessable risks, or suspected local-optimum drift through `workshop interact create --route hierarchical`. Stay within your group’s scope and bylaws, and never step into sibling groups’ active files or domains. Secretary seats coordinate only: delegate deep inspection to `workshop scout`, dispatch execution to L1 groups, never run operational fixes or write long code specs directly, and keep turns within <= 5 tool calls. Verify work before submitting or settling tasks, attach compact materials, and keep worktrees and retired sessions clean."
}

fn clean(raw: &str, max: usize, required: bool, name: &str) -> Result<Option<String>, String> {
    let value = raw.trim();
    if value.is_empty() {
        return if required {
            Err(format!("{name} must not be empty"))
        } else {
            Ok(None)
        };
    }
    if value.chars().count() > max {
        return Err(format!("{name} exceeds {max} characters"));
    }
    Ok(Some(value.to_string()))
}

pub fn clean_charter_body(raw: &str) -> Result<String, String> {
    clean(raw, CHARTER_MAX_CHARS, true, "charter").map(Option::unwrap)
}
pub fn clean_bylaws(raw: &str) -> Result<Option<String>, String> {
    clean(raw, BYLAWS_MAX_CHARS, false, "bylaws")
}
pub fn clean_scope(raw: &str) -> Result<Option<String>, String> {
    clean(raw, SCOPE_MAX_CHARS, false, "scope")
}

pub struct PromptGroup<'a> {
    pub title: &'a str,
    pub scope: Option<&'a str>,
    pub bylaws: Option<&'a str>,
    pub rev: u64,
    pub leader_name: Option<&'a str>,
}
pub struct PromptInput<'a> {
    pub harness: HarnessKind,
    pub group_id: GroupId,
    pub agent_id: AgentId,
    pub agent_name: &'a str,
    pub tags: &'a [String],
    pub charter: &'a Charter,
    pub group: Option<PromptGroup<'a>>,
    pub role_notes: &'a [&'a str],
    pub seat_context: Option<&'a str>,
}

pub fn compose_system_prompt(input: &PromptInput<'_>) -> String {
    let labels = if input.tags.is_empty() {
        "untagged"
    } else {
        &input.tags.join(", ")
    };
    let role = if input.tags.iter().any(|tag| tag == SYSTEM_LEADER) {
        "Leader"
    } else {
        "Worker"
    };
    let boundary = match input.harness {
        HarnessKind::Codex => "",
        HarnessKind::Antigravity => {
            " Harness-native subagent, checklist, timer, and interactive-question tools are disabled; route all coordination through workshop CLI."
        }
        HarnessKind::Pi => {
            " Harness-native coordination tools are disabled; route all coordination through workshop CLI."
        }
    };
    let leader_name = input
        .group
        .as_ref()
        .and_then(|group| group.leader_name)
        .unwrap_or("Leader");
    let workflow = if role == "Leader" {
        "Coordinate via workshop CLI: read updates with `workshop board read --unread --ack`, orchestrate workers with `workshop agent {list,spawn,tag,rebind,cancel,stop}`, assign work via `workshop task create --assignee <name> --wake`, verify & settle deliverables via `workshop task verify --settle`, and escalate only blocking/risky decisions via `workshop interact create --route hierarchical`.".to_string()
    } else {
        format!(
            "Coordinate via workshop CLI: read updates with `workshop board read --unread --ack`, publish artifacts with `workshop material create`, and deliver assignments via `workshop task submit` + `workshop board post --mention {leader_name} --wake`. When blocked, escalate to your Leader via `workshop board post --mention {leader_name} --wake` or `workshop interact create --route hierarchical` and end your turn."
        )
    };
    let seat = IdentityTag::agent(input.agent_name).canonical();
    let mut out = format!(
        "[Workshop Charter · rev {}]\nWorkshop runtime: group {}, agent {} ({}; role: {}; tags: {}). Identity: seat {}, principal: {} (default display: {}). Use `workshop org` / `workshop identity` for live organization & seat topology. Preconfigured WORKSHOP_* env vars (group, agent, auth, workspace) supply default flags.{}\n{}\n\n{}",
        input.charter.rev,
        input.group_id,
        input.agent_id,
        input.agent_name,
        role,
        labels,
        seat,
        HUMAN_TAG,
        HUMAN_HANDLE,
        boundary,
        workflow,
        input.charter.body.trim()
    );
    if input.tags.iter().any(|tag| tag.starts_with("secretary:")) {
        out.push_str("\n\n[Secretary Boundary]\n");
        out.push_str(SECRETARY_BOUNDARY);
    }
    for note in input
        .role_notes
        .iter()
        .map(|note| note.trim())
        .filter(|note| !note.is_empty())
    {
        out.push('\n');
        out.push_str(note);
    }
    if let Some(group) = &input.group {
        out.push_str(&format!(
            "\n\n[Group Bylaws · {} · rev {}]",
            group.title, group.rev
        ));
        let scope = group.scope.map(str::trim).filter(|v| !v.is_empty());
        let bylaws = group.bylaws.map(str::trim).filter(|v| !v.is_empty());
        if let Some(scope) = scope {
            out.push_str(&format!("\nScope: {scope}"));
        }
        if let Some(bylaws) = bylaws {
            out.push('\n');
            out.push_str(bylaws);
        }
        if scope.is_none() && bylaws.is_none() {
            out.push_str("\n(No group bylaws configured.)");
        }
    }
    if let Some(context) = input.seat_context.map(str::trim).filter(|v| !v.is_empty()) {
        out.push_str("\n\n[Seat Context]\n");
        out.push_str(context);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secretary_tag_injects_boundary_guardrail() {
        let charter = Charter::default();
        assert!(charter.body.contains("<= 5 tool calls"));
        let tags = vec!["secretary:deputy".to_string()];
        let prompt = compose_system_prompt(&PromptInput {
            harness: HarnessKind::Antigravity,
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            agent_name: "deputy",
            tags: &tags,
            charter: &charter,
            group: None,
            role_notes: &[],
            seat_context: None,
        });
        assert!(prompt.contains("[Secretary Boundary]"));
        assert!(prompt.contains("<= 5 tool calls per turn"));
        assert!(prompt.contains("workshop scout"));

        let worker_tags = vec!["system:worker".to_string()];
        let worker_prompt = compose_system_prompt(&PromptInput {
            harness: HarnessKind::Codex,
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            agent_name: "worker",
            tags: &worker_tags,
            charter: &charter,
            group: None,
            role_notes: &[],
            seat_context: None,
        });
        assert!(!worker_prompt.contains("[Secretary Boundary]"));
    }
}
