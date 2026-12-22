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
    "1. Identity & Live Org: Tags are `<name>#<kind>`: human `hanyuanxi#human` (display/mention: `hanyuanxi`), seats `<seat>#agent`. Query live state via `workshop org` / `workshop identity` instead of static memory.\n2. Tree Intelligence & Two-Hop Delegation: Non-leaf seats (Secretary Chief, Secretary Deputies, Group Leaders) stay on risk judgment, routing, and verification—never run leaf commands, operational scripts, or deep scans inline. Across all groups (including `core-business`), route by pricing: `1x` `workshop scout` (`pi-light`, zero-worktree ephemeral) read-only/watch; `~3x` `codex-light` ⇄ `agy-light` bounded edits; `~8x` omit `--template` / `agy-standard` (`gemini-helium-high`) cross-module; `~25x` `codex-standard` (`gpt-6.3-astra`) heavy work; never assign `agy-neon-standard` to leaves. Split with `1x` scout -> Material -> `--from-material` into a clean `3x~8x` leaf for higher first-pass rate and ~70% quota savings.\n3. Workspace Hygiene: Keep primary checkouts read-only; edit only in isolated `workshop workspace` worktrees and clean up on settle. Never intrude on sibling domains or run unscoped `$HOME` scans.\n4. Native Coordination & Escalation: Route via `workshop` CLI only (never harness subagent/timer/question tools). Proceed on clear net-positive work; FYI/ack/confirmation posts must not pass `--wake`. Escalate blockers (`Worker -> Group Leader -> Secretary -> hanyuanxi`) via `workshop interact create --route hierarchical`, checking `last_human_at` before overriding fresh human decisions.\n5. Evidence & Outbound Redlines: Verify before submit/settle; pass large bodies via `Material` (`--from-material`). Never expose plaintext secrets; external channel publishing belongs exclusively to the Secretary Chief (default active channel bot)."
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
    pub is_secretary: bool,
    pub charter: &'a Charter,
    pub group: Option<PromptGroup<'a>>,
    pub role_notes: &'a [&'a str],
    pub seat_context: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PromptRole {
    SecretaryChief,
    SecretaryDeputy,
    GroupLeader,
    LeafWorker,
}

impl PromptRole {
    fn resolve(is_secretary: bool, tags: &[String]) -> Self {
        let has_leader = tags.iter().any(|tag| tag == SYSTEM_LEADER);
        let has_deputy = tags.iter().any(|tag| tag == "secretary:deputy");
        let has_secretary_tag = tags.iter().any(|tag| tag.starts_with("secretary:"));
        if is_secretary && has_leader {
            Self::SecretaryChief
        } else if has_deputy || (is_secretary && has_secretary_tag && !has_leader) {
            Self::SecretaryDeputy
        } else if has_leader {
            Self::GroupLeader
        } else {
            Self::LeafWorker
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::SecretaryChief => "Secretary Chief",
            Self::SecretaryDeputy => "Secretary Deputy",
            Self::GroupLeader => "Group Leader",
            Self::LeafWorker => "Leaf Worker",
        }
    }

    fn workflow(self, leader_name: &str) -> String {
        match self {
            Self::SecretaryChief => "Coordinate via workshop CLI (`workshop secretary snapshot|radar|dispatch|dispatches`, `workshop group wake|hint`, `workshop interact`, `workshop board read --unread --ack`).\nDelegate deep log/source inspection to `workshop scout`, check target `last_human_at` before interrupting L1 leaders, and prefer `when_idle` with `auto_deliver`.\nCoordinate only (<= 5 tool calls per turn: read -> decide -> dispatch -> stop); never execute operational fixes or write multi-hundred-line code specs inline.\nExternal channel publishing belongs exclusively to the Secretary Chief (default active channel bot).".into(),
            Self::SecretaryDeputy => "Coordinate within your assigned domain via workshop CLI (`workshop secretary snapshot|radar|dispatch|dispatches`, `workshop board read --unread --ack`).\nDelegate deep log/source inspection to `workshop scout`; dispatch execution to L1 groups via `workshop secretary dispatch` and manage non-leader seats with `rebind`.\nCoordinate only (<= 5 tool calls per turn: read -> decide -> dispatch -> stop); never execute operational fixes or write multi-hundred-line code specs inline.\nEscalate cross-domain, human, and external channel publishing decisions to the Secretary Chief.".into(),
            Self::GroupLeader => "Coordinate via workshop CLI: read updates with `workshop board read --unread --ack`; across all groups (including `core-business`), route by pricing: `1x` `workshop scout` (`pi-light`, zero-worktree ephemeral) read-only/watch; `~3x` `codex-light` ⇄ `agy-light` bounded edits; `~8x` omit `--template` / `agy-standard` (`gemini-helium-high`) cross-module; `~25x` `codex-standard` (`gpt-6.3-astra`) heavy work. Split with `1x` scout -> focused Material -> `--from-material` into a clean `3x~8x` leaf for higher first-pass rate and ~70% quota savings.\nOrchestrate workers with `workshop agent {list,spawn,tag,rebind,cancel,stop}` and assign work via `workshop task create --assignee <name> --wake`. Never pick `agy-neon-standard` for leaf workers (reserved for Leaders & Secretary Deputies).\nVerify and settle deliverables via `workshop task verify --settle`, never pass `--wake` on pure FYI/ack/confirmation posts, and escalate only blocking or risky decisions via `workshop interact create --route hierarchical`.".into(),
            Self::LeafWorker => format!(
                "Coordinate via workshop CLI: read updates with `workshop board read --unread --ack` and publish artifacts with `workshop material create`.\nDeliver assignments via `workshop task submit --wake` + `workshop board post --mention {leader_name} --wake` (never pass `--wake` on pure FYI/ack/confirmation posts).\nWhen blocked, escalate to {leader_name} via `workshop board post --mention {leader_name} --wake` or `workshop interact create --route hierarchical` and end your turn."
            ),
        }
    }
}

pub fn compose_system_prompt(input: &PromptInput<'_>) -> String {
    let labels = if input.tags.is_empty() {
        "untagged"
    } else {
        &input.tags.join(", ")
    };
    let role = PromptRole::resolve(input.is_secretary, input.tags);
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
    let workflow = role.workflow(leader_name);
    let seat = IdentityTag::agent(input.agent_name).canonical();
    let mut out = format!(
        "[Workshop Charter · rev {}]\nWorkshop runtime: group {}, agent {} ({}; role: {}; tags: {}). Identity: seat {}, principal: {} (default display: {}). Use `workshop org` / `workshop identity` for live organization & seat topology. Preconfigured WORKSHOP_* env vars (group, agent, auth, workspace) supply default flags.{}\n{}\n\n{}",
        input.charter.rev,
        input.group_id,
        input.agent_id,
        input.agent_name,
        role.label(),
        labels,
        seat,
        HUMAN_TAG,
        HUMAN_HANDLE,
        boundary,
        workflow,
        input.charter.body.trim()
    );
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

    fn render(is_secretary: bool, tags: &[&str], name: &str, harness: HarnessKind) -> String {
        let charter = Charter::default();
        let owned: Vec<String> = tags.iter().map(|t| (*t).to_string()).collect();
        compose_system_prompt(&PromptInput {
            harness,
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            agent_name: name,
            tags: &owned,
            is_secretary,
            charter: &charter,
            group: None,
            role_notes: &[],
            seat_context: None,
        })
    }

    #[test]
    fn default_charter_has_five_axioms_within_limit() {
        let body = default_charter_body();
        assert!(body.chars().count() <= CHARTER_MAX_CHARS);
        for axiom in [
            "1. Identity & Live Org:",
            "2. Tree Intelligence & Two-Hop Delegation:",
            "3. Workspace Hygiene:",
            "4. Native Coordination & Escalation:",
            "5. Evidence & Outbound Redlines:",
        ] {
            assert!(body.contains(axiom), "missing axiom: {axiom}");
        }
        assert!(body.contains("workshop interact create --route hierarchical"));
        assert!(body.contains("default active channel bot"));
        assert!(body.contains("core-business"));
        assert!(body.contains("workshop scout"));
        assert!(body.contains("pi-light"));
        assert!(body.contains("agy-standard"));
        assert!(body.contains("gemini-helium-high"));
        assert!(body.contains("agy-neon-standard"));
        assert!(body.contains("codex-light"));
        assert!(body.contains("agy-light"));
        assert!(body.contains("codex-standard"));
        assert!(body.contains("gpt-6.3-astra"));
        assert!(body.contains("`1x`"));
        assert!(body.contains("`~3x`"));
        assert!(body.contains("`~8x`"));
        assert!(body.contains("`~25x`"));
        assert!(body.contains("--from-material"));
        assert!(body.contains("~70%"));
        assert!(body.contains("must not pass `--wake`"));
    }

    #[test]
    fn prompt_roles_are_orthogonal_and_deduplicated() {
        let chief = render(true, &[SYSTEM_LEADER], "chief", HarnessKind::Antigravity);
        assert!(chief.contains("role: Secretary Chief"));
        assert!(chief.contains("workshop secretary snapshot|radar|dispatch|dispatches"));
        assert!(chief.contains("last_human_at"));
        assert_eq!(chief.matches("<= 5 tool calls").count(), 1);
        assert!(!chief.contains("[Secretary Boundary]"));
        assert!(!chief.contains("workshop task submit"));

        for (is_sec, tags) in [
            (false, &[SYSTEM_WORKER, "secretary:deputy"][..]),
            (true, &[SYSTEM_WORKER, "secretary:deputy"][..]),
            (true, &[SYSTEM_WORKER, "secretary:ops"][..]),
        ] {
            let deputy = render(is_sec, tags, "deputy", HarnessKind::Antigravity);
            assert!(deputy.contains("role: Secretary Deputy"));
            assert!(!deputy.contains("role: Worker"));
            assert!(!deputy.contains("workshop task submit"));
            assert_eq!(deputy.matches("<= 5 tool calls").count(), 1);
            assert_eq!(deputy.matches("workshop secretary dispatch").count(), 1);
            assert!(deputy.contains("workshop scout"));
            assert!(!deputy.contains("[Secretary Boundary]"));
        }

        let leader = render(false, &[SYSTEM_LEADER], "leader", HarnessKind::Codex);
        assert!(leader.contains("role: Group Leader"));
        assert!(leader.contains("workshop task verify --settle"));
        assert!(leader.contains("core-business"));
        assert!(leader.contains("workshop scout"));
        assert!(leader.contains("agy-standard"));
        assert!(leader.contains("gemini-helium-high"));
        assert!(leader.contains("agy-neon-standard"));
        assert!(leader.contains("codex-light"));
        assert!(leader.contains("agy-light"));
        assert!(leader.contains("codex-standard"));
        assert!(leader.contains("gpt-6.3-astra"));
        assert!(leader.contains("--from-material"));
        assert!(leader.contains("~70%"));
        assert!(leader.contains("never pass `--wake`"));
        assert!(!leader.contains("role: Secretary Chief"));
        assert!(!leader.contains("role: Secretary Deputy"));
        assert!(!leader.contains("workshop secretary dispatch"));
        assert!(!leader.contains("<= 5 tool calls"));
        assert!(!leader.contains("[Secretary Boundary]"));

        for is_sec in [false, true] {
            let worker = render(is_sec, &[SYSTEM_WORKER], "worker", HarnessKind::Codex);
            assert!(worker.contains("role: Leaf Worker"));
            assert!(worker.contains("workshop task submit --wake"));
            assert!(worker.contains("never pass `--wake`"));
            assert!(!worker.contains("workshop secretary dispatch"));
            assert!(!worker.contains("<= 5 tool calls"));
            assert!(!worker.contains("[Secretary Boundary]"));
        }
    }
}
