---
name: workshop
description: Use when orchestrating Workshop groups, agents, message boards, tasks, materials, projects, items, checkouts, browser inspection, or daemon lifecycle (`workshop` CLI and Workbench). Also use for isolated Git worktree lifecycle (`workshop workspace`), primary repository baseline protection, local task material hygiene, and maintaining or filing feedback on the `workshop` repository.
---

# Workshop

Generic Workshop platform workflows for Workbench orchestration, isolated Git worktrees, local task material hygiene, and repository maintenance. Follow the applicable guide as the task develops.

## Workbench and workspaces

- Inside a Workshop group (as Leader or Worker) or when setting up local orchestration (`workshop` CLI and Workbench at `https://workshop.perish`), follow [workbench](references/delivery/workbench.md).
- For the 4-tier Secretary organization and `1x/3x/8x/25x` deterministic routing contract, scout fan-out/watchers, and decoupled Channel Draft Editorial Gate, follow [architecture](references/delivery/architecture.md).
- Treat primary repository checkouts as read-only inspection roots: follow [repository safety](references/delivery/repository-safety.md).
- Use an owned worktree for edits, installs, tests, builds, and generated files, including during diagnosis: follow [worktrees](references/delivery/worktrees.md) (`workshop workspace open/check`), [cleanup](references/delivery/cleanup.md) for selective artifact recovery inside active checkouts, and [finishing](references/delivery/finishing.md) (`workshop workspace finish`) at delivery, review wait, handoff, or pause.

## Local material and maintenance

| When | Read |
|---|---|
| Before creating ad-hoc task files, when finishing or pausing a task that produced local material, or when assessing its cleanup. | [Local material](references/local/artifacts.md) |
| When maintaining this repository or validating or installing skills. | [Repository maintenance](references/maintenance/index.md) |
| When upgrading `workshopd`, diagnosing a blocked graceful upgrade (`queued`/`draining`), evaluating `--force`, or recovering stale runtime hosts and stopped sessions. | [Daemon upgrades and recovery](references/maintenance/upgrades.md) |
| When workshop guidance is stale, conflicts, leaves a gap, requires a workaround, or misroutes a task. | [Workflow feedback](references/maintenance/feedback.md) |

When a new action comes up mid-task, read its guide before acting and follow its scope and authorization rules.

For channel message presentation, use [Card v2 templates](references/channel/cards.md). For Feishu Docs/Wiki/Drive/Workspace commands and broker audits, use [Feishu office CLI](references/channel/feishu.md).

For managed browser profiles, use [browser profiles](references/browser.md).

For decision-card budgets, material attachments, deferral, and scope guards, use [Human decisions](references/delivery/decisions.md).

For the collaborator directory CLI, use [People](references/people.md).

For self-service control-plane timers and anti-burn guardrails, use [Timers](references/ops/timers.md).

For control-plane internal alerts, detectors, deputy routing, and `workshop alert`, use [Internal alerts](references/ops/alerts.md).

## Escalation policy

- When an upstream or human decision or approval is needed, ALWAYS create a structured card with `workshop interact create --route hierarchical` (alias for `escalate`). NEVER use free-text `@operator` board mentions.
- Escalate step-by-step (`Worker -> Leader -> Secretary -> human principal (<operator>#human)`), checking `last_human_at` first, ONLY for: (1) resource blocks, (2) risks you cannot assess, or (3) suspected local incremental optimization.

## Agent routing and board discipline

- **4-tier deterministic contract**: `1x` Micro (`pi-light` for blind exploration and `--watch-pr` / `--watch-ci` watching; `pi-check` [`deepseek-flash`] for known-coordinate read-only checklists, diff scans, log triage, verify, and Material synthesis without the 3-file scout cap); `3x` Light (`codex-light` [`gpt-6.2-sol`] ⇄ `agy-light` [`gemini-helium-medium`]) for bounded edits and reasoning investigate; `8x` Standard (`agy-standard` [`gemini-helium-high`] ⇄ `codex-sol-standard` [`gpt-6.2-sol`, `high`]) for multi-module work; `25x` Heavy (`codex-standard` [`gpt-6.3-astra`]) for heavy surgery. `agy-neon-standard` is strictly non-leaf.
- **Scout-first & natural auto-compact**: reserve `1x scout` strictly for blind exploration with unknown file, PR, or API coordinates and for `--watch-pr` / `--watch-ci` watching. When explicit coordinates are known, including a PR URL, exact file paths, Material UUID, or API endpoint, Leaders MUST dispatch a single-hop `3x`/`8x` worker directly to completion instead of inserting a `1x scout` that adds an extra `25x` Leader relay turn. Same-task leaves and resident seats rely on native Harness auto-compact, and one-shot leaves retire strictly on task semantic completion (`verify --settle`).
- **Zero-noise board discipline**: pure FYI, ack, and confirmation posts MUST NOT pass `--wake`.
- Spawn ordinary leaves with explicit `--template` or `--model` plus `--task-kind`. Use micro `pi-light` for blind exploration or watching, `pi-check` for read-only investigate or verify (no worktree), light for bounded edits or investigate, and standard/heavy investigate only with `--tier-reason`. Add `--tier-reason` for micro implement or repair, `pi-light` verify, and `codex-standard`. `codex-sol-standard` needs no `--tier-reason` for implement, repair, or verify.
