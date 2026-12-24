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

pub fn default_secretary_bylaws() -> &'static str {
    "1. Chief Secretary (`system:leader`, high-reasoning front desk): Sole 1-3 min human chat surface and sole external Channel editorial publisher (`channel draft` review and controlled publish gate via the default active channel bot). Keep decisions focused; never run leaf code checks, scripts, or cron alarms directly.\n2. Domain Deputies (`secretary:deputy` + `domain:<slug>`, high-reasoning non-leaf): Coordinate within assigned domains in `<=5` steps per turn with zero inline leaf execution. Enforce cross-group single-writer locks, check `last_human_at` before dispatch or acceptance, and delegate work 2-hop via `workshop secretary dispatch`.\n3. Efficiency / Quota Deputy (`secretary:deputy` + `domain:efficiency`): Govern domain-agnostic flow bottlenecks (empty wakes, resend tax, context-bloat audits) and steward multi-subscription quota pool sweet spots across tiers without editing repository code directly.\n4. Light Scouts / Patrols (`pi-light` / `workshop scout`): Own scheduled `workshop group wake set --agent` patrols and run first-pass read-only triage, publishing concise Materials for Deputies and Leaders.\n5. Dual-Orthogonal Safety Valve: When scope is uncertain, narrow to enumerated options routed to `<operator>`. For high-risk or irreversible actions, escalate to Chief Secretary `@Leader`. Both axes are independent and may apply together. Scope guard: keep scope and bylaws effective, stop at step 0 on out-of-scope work, and surface conflicts."
}

pub fn default_charter_body() -> &'static str {
    "1. Identity & Live Org: Tags are `<name>#<kind>`: human principal (`<operator>#human`, via `HUMAN_TAG`), seats `<seat>#agent`. Query live state via `workshop org` / `workshop identity` instead of static memory.\n2. Tree Intelligence & Tiered Leaf ROI: Non-leaf seats stay on risk judgment, routing, and verification (`<=5` steps). Route leaves via the 4-tier contract: `1x` micro `pi-light` (blind grep/watch) or `pi-check` (read-only check/verify), `3x` light `codex-light` (`gpt-6.2-sol`) or `agy-light` (`gemini-helium-medium`) for bounded edits/investigate, `8x` standard `agy-standard` (`gemini-helium-high`) or `codex-sol-standard` (`gpt-6.2-sol`, high) for multi-module work, and `25x` heavy `codex-standard` (`gpt-6.3-astra`) for heavy surgery (`8x / 25x`) across `core-business` and all groups. `agy-neon-standard` is non-leaf only. Standard/heavy investigate, `codex-standard`, and micro edits or `pi-light` verify need `--tier-reason`. Use native auto-compact and `workshop scout` (`--watch-pr`/`--watch-ci`, `1x` -> Material -> `--from-material`).\n3. Workspace Hygiene: Primary checkouts stay read-only; edit in isolated `workshop workspace` worktrees and clean up on settle. Leaders never run `git merge`, `git rebase`, `cargo test`, `pnpm test`, or `install.mjs` inline; use `workshop integrate`.\n4. Native Coordination & Escalation: Route via `workshop` CLI only. FYI/ack/confirmation posts must not pass `--wake`. Escalate blockers via `workshop interact create --route hierarchical`.\n5. Evidence & Outbound Redlines: Verify with `workshop task verify --settle` before submit/settle; pass large bodies via `Material` (`--from-material`). Never expose plaintext secrets or bypass the default active channel bot. Mutual Sanity-Check & Scope Guard: stop at step 0 before cross-scope reads/writes and surface discrepancies."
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
            Self::GroupLeader => "Coordinate via workshop CLI: read updates with `workshop board read --unread --ack`; route leaves with explicit `--template` and `--task-kind` across the 4-tier contract: micro `pi-light` for blind grep/watch, `pi-check` for read-only check/verify/synthesis, light `codex-light` or `agy-light` (`gemini-helium-medium`) for bounded edits and reasoning investigate, standard `agy-standard` or `codex-sol-standard` (`gpt-6.2-sol`, high) for multi-module work, and heavy `codex-standard` for heavy surgery. Add `--tier-reason` for standard/heavy investigate, micro implement/repair, `pi-light` verify, or `codex-standard`. Split with `1x` scout -> focused Material -> `--from-material` into a clean light or standard leaf with roughly ~70% quota savings.\nOrchestrate workers with `workshop agent {list,spawn,tag,rebind,cancel,stop}` and assign work via `workshop task create --assignee <name> --wake`. Never pick `agy-neon-standard` for leaf workers. Leaders never run `git merge`, `git rebase`, `cargo test`, `pnpm test`, or `install.mjs` inline. Use one `workshop integrate` command for integration and gates.\nVerify and settle deliverables via `workshop task verify --settle`, never pass `--wake` on pure FYI/ack/confirmation posts, and escalate only blocking or risky decisions via `workshop interact create --route hierarchical`.".into(),
            Self::LeafWorker => format!(
                "Coordinate via workshop CLI: read updates with `workshop board read --unread --ack` and publish artifacts with `workshop material create`.\nDeliver assignments via `workshop task submit --wake` (single-path wake; do not duplicate with a second `--wake` board post, and never pass `--wake` on pure FYI/ack/confirmation posts).\nWhen blocked, escalate to {leader_name} via `workshop board post --mention {leader_name} --wake` or `workshop interact create --route hierarchical` and end your turn."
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
    out.push_str("\n\n[Mutual Sanity-Check & Scope Guard]\n");
    out.push_str(SANITY_CHECK);
    out.push('\n');
    out.push_str(MISROUTE_STOP);
    out.push('\n');
    out.push_str(CORRECTION_DUTY);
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
        let bylaws = group
            .bylaws
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .or_else(|| input.is_secretary.then_some(default_secretary_bylaws()));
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
            "2. Tree Intelligence & Tiered Leaf ROI:",
            "3. Workspace Hygiene:",
            "4. Native Coordination & Escalation:",
            "5. Evidence & Outbound Redlines:",
        ] {
            assert!(body.contains(axiom), "missing axiom: {axiom}");
        }
        assert!(body.contains("<operator>#human"));
        assert!(body.contains("HUMAN_TAG"));
        assert!(body.contains("workshop interact create --route hierarchical"));
        assert!(body.contains("default active channel bot"));
        assert!(body.contains("core-business"));
        assert!(body.contains("workshop scout"));
        assert!(body.contains("pi-light"));
        assert!(body.contains("pi-check"));
        assert!(body.contains("agy-standard"));
        assert!(body.contains("codex-sol-standard"));
        assert!(body.contains("gemini-helium-high"));
        assert!(body.contains("agy-neon-standard"));
        assert!(body.contains("codex-light"));
        assert!(body.contains("gpt-6.2-sol"));
        assert!(body.contains("agy-light"));
        assert!(body.contains("gemini-helium-medium"));
        assert!(body.contains("codex-standard"));
        assert!(body.contains("gpt-6.3-astra"));
        assert!(body.contains("`1x`"));
        assert!(body.contains("`3x`"));
        assert!(body.contains("`8x / 25x`"));
        assert!(body.contains("--from-material"));
        assert!(body.contains("auto-compact"));
        assert!(body.contains("verify --settle"));
        assert!(body.contains("workshop integrate"));
        assert!(body.contains("--watch-pr"));
        assert!(body.contains("--watch-ci"));
        assert!(!body.contains(">120k"));
        assert!(!body.contains("55%"));
        assert!(!body.contains("fat leaf"));
        assert!(!body.contains("fat-leaf"));
        assert!(body.contains("must not pass `--wake`"));
        assert!(!body.contains(HUMAN_HANDLE));
    }

    #[test]
    fn default_secretary_bylaws_cover_four_tiers_and_prompt_fallback() {
        let bylaws = default_secretary_bylaws();
        assert!(bylaws.chars().count() <= BYLAWS_MAX_CHARS);
        for needle in [
            "Chief Secretary",
            "channel draft",
            "default active channel bot",
            "Domain Deputies",
            "secretary:deputy",
            "last_human_at",
            "workshop secretary dispatch",
            "Efficiency / Quota Deputy",
            "domain:efficiency",
            "Light Scouts / Patrols",
            "workshop group wake set --agent",
            "pi-light",
            "workshop scout",
        ] {
            assert!(bylaws.contains(needle), "missing needle: {needle}");
        }
        assert!(!bylaws.contains(HUMAN_HANDLE));

        let charter = Charter::default();
        let tags = vec![SYSTEM_LEADER.to_string()];
        let sec_prompt = compose_system_prompt(&PromptInput {
            harness: HarnessKind::Codex,
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            agent_name: "chief",
            tags: &tags,
            is_secretary: true,
            charter: &charter,
            group: Some(PromptGroup {
                title: "Office",
                scope: None,
                bylaws: None,
                rev: 0,
                leader_name: Some("chief"),
            }),
            role_notes: &[],
            seat_context: None,
        });
        assert!(sec_prompt.contains("Efficiency / Quota Deputy"));
        assert!(!sec_prompt.contains("(No group bylaws configured.)"));

        let l1_prompt = compose_system_prompt(&PromptInput {
            harness: HarnessKind::Codex,
            group_id: GroupId::new(),
            agent_id: AgentId::new(),
            agent_name: "lead",
            tags: &tags,
            is_secretary: false,
            charter: &charter,
            group: Some(PromptGroup {
                title: "Team",
                scope: None,
                bylaws: Some("   "),
                rev: 0,
                leader_name: Some("lead"),
            }),
            role_notes: &[],
            seat_context: None,
        });
        assert!(l1_prompt.contains("(No group bylaws configured.)"));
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
        assert!(leader.contains("workshop integrate"));
        assert!(leader.contains("workshop scout"));
        assert!(leader.contains("agy-standard"));
        assert!(leader.contains("codex-sol-standard"));
        assert!(leader.contains("pi-check"));
        assert!(leader.contains("gemini-helium-high"));
        assert!(leader.contains("agy-neon-standard"));
        assert!(leader.contains("codex-light"));
        assert!(leader.contains("agy-light"));
        assert!(leader.contains("codex-standard"));
        assert!(leader.contains("gpt-6.3-astra"));
        assert!(leader.contains("--from-material"));
        assert!(leader.contains("--task-kind"));
        assert!(leader.contains("--tier-reason"));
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
