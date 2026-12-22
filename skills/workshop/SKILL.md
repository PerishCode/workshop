---
name: workshop
description: Use when orchestrating Workshop groups, agents, message boards, tasks, materials, projects, items, checkouts, browser inspection, or daemon lifecycle (`workshop` CLI and Workbench). Also use for isolated Git worktree lifecycle (`workshop workspace`), primary repository baseline protection, local task material hygiene, and maintaining or filing feedback on the `workshop` repository.
---

# Workshop

Generic Workshop platform workflows for Workbench orchestration, isolated Git worktrees, local task material hygiene, and repository maintenance. Follow the applicable guide as the task develops.

## Workbench and workspaces

- Inside a Workshop group (as Leader or Worker) or when setting up local orchestration (`workshop` CLI and Workbench at `https://workshop.perish`), follow [workbench](references/delivery/workbench.md).
- For the 4-tier Secretary organization, 3-tier `1x/3x/8x/25x` deterministic routing contract, scout fan-out/watchers, and decoupled Channel Draft Editorial Gate, follow [architecture](references/delivery/architecture.md).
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

## Escalation policy

- When an upstream or human decision or approval is needed, ALWAYS create a structured card with `workshop interact create --route hierarchical` (alias for `escalate`). NEVER use free-text `@operator` board mentions.
- Escalate step-by-step (`Worker -> Leader -> Secretary -> human principal (<operator>#human)`), checking `last_human_at` first, ONLY for: (1) resource blocks, (2) risks you cannot assess, or (3) suspected local incremental optimization.

## Agent routing and board discipline

- **3-tier deterministic contract (all groups, including `core-business`)**: `1x` Scout (`workshop scout` / `pi-light`, zero-worktree) for read-only lookups, `--target` fan-out, and `--watch-pr`; `3x` Light-Edit (`codex-light` [`gpt-6.2-sol`] ⇄ `agy-light` [`gemini-helium-medium`]) for spec-locked edits; `8x / 25x` Standard (`agy-standard` [`gemini-helium-high`, `8x`] default workhorse; `codex-standard` [`gpt-6.3-astra`, `25x`] heavy backend/concurrency/RCA). `agy-neon-standard` is strictly non-leaf (Leaders & Secretary Deputies only).
- **Scout-first & natural auto-compact**: prefer `1x scout` -> localization Material -> `--from-material` into a clean short-context `3x/8x` leaf. Same-task leaves and resident seats rely on native Harness auto-compact (preserving warm prefix cache, identity, and wake routes); one-shot leaves retire strictly on task semantic completion (`verify --settle`), and use `1x` `--watch-pr` / `--watch-ci` scouts instead of parking coding seats on CI loops.
- **Zero-noise board discipline**: pure FYI, ack, and confirmation posts MUST NOT pass `--wake`.
- Optional `routing:light-canary` (`workshop group update --label routing:light-canary`) opts bounded edits into dual-pool `codex-light` ⇄ `agy-light` quota balance; scouting uses `workshop scout` regardless of group labels.
