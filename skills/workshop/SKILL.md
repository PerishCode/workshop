---
name: workshop
description: Use when orchestrating Workshop groups, agents, message boards, tasks, materials, projects, items, checkouts, browser inspection, or daemon lifecycle (`workshop` CLI and Workbench). Also use for isolated Git worktree lifecycle (`workshop workspace`), primary repository baseline protection, local task material hygiene, and maintaining or filing feedback on the `workshop` repository.
---

# Workshop

Generic Workshop platform workflows for Workbench orchestration, isolated Git worktrees, local task material hygiene, and repository maintenance. Follow the applicable guide as the task develops.

## Workbench and workspaces

- Inside a Workshop group (as Leader or Worker) or when setting up local orchestration (`workshop` CLI and Workbench at `https://workshop.perish`), follow [workbench](references/delivery/workbench.md).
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
- Escalate ONLY for: (1) resource blocks, (2) risks you cannot assess, or (3) suspected local incremental optimization (资源阻塞 / 无法判定的风险 / 疑似局部渐进优化).

## Agent routing and board discipline

- **Read-only scouting (all groups, including `core-business`)**: Default to `workshop scout` (`pi-light`, zero-worktree ephemeral) for read-only log, code, CI investigation, and verification.
- **Leaf coding tier**: Omit `--template` by default (or explicitly pick `agy-standard` [`gemini-helium-high`] or `codex-standard`); ordinary leaf workers MUST NOT use `agy-neon-standard` (reserved for non-leaf Leaders and Secretary Deputies).
- **Zero-noise board discipline**: Pure FYI, ack, and confirmation posts MUST NOT pass `--wake`.
- Optional `routing:light-canary` (`workshop group update --label routing:light-canary`) opts bounded edits into `codex-light` only; scouting uses `workshop scout` regardless of group labels.
