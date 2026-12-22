# Workshop

Workshop is a local-first orchestration daemon (`workshopd`), CLI (`workshop`), and web Workbench for coordinating multi-agent engineering groups across Codex, Antigravity (`agy`), and Pi runtimes.

Every group runs with explicit role separation, isolated Git worktrees, structured Materials, human decision gates (`interact`), and decoupled external messaging channels.

## Quick Start

Prerequisites: Rust (edition 2024), Node.js 24+, pnpm 11+.

```sh
pnpm install
pnpm -C tools/install start
workshop setup
workshop daemon up
workshop daemon status
workshop harness list
workshop open
```

To stop the daemon after active work finishes:

```sh
workshop daemon down
```

Use `workshop publish --dry-run --source . --json` to verify a clean public-ready snapshot.

## Architecture Pillars

### 1. 4-Tier Secretary Organization & 2-Hop Handoff

Configuring a Secretary group (`workshop secretary config --group <name|uuid>`) seeds default 4-tier bylaws when empty and falls back to them in prompt preview and live composition:

| Tier | Seat / Tags | Responsibility |
| --- | --- | --- |
| 1 | Chief Secretary (`system:leader`) | Sole 1-3 min human chat surface and sole external Channel editorial publisher (`channel draft` review and publish gate via the default active channel bot). Never runs leaf checks or cron alarms directly. |
| 2 | Domain Deputies (`secretary:deputy`, `domain:<slug>`) | High-reasoning non-leaf coordination (`<=5` steps/turn). Enforce cross-group single-writer locks, inspect `last_human_at` before dispatch or acceptance, and delegate 2-hop via `workshop secretary dispatch`. |
| 3 | Efficiency / Quota Deputy (`secretary:deputy`, `domain:efficiency`) | Domain-agnostic flow bottleneck governance (empty wakes, resend tax, context-bloat audits) and multi-subscription quota pool sweet-spot stewardship. |
| 4 | Light Scouts / Patrols (`pi-light` / `workshop scout`) | Own scheduled `workshop group wake set --agent` patrols (keeping the Chief free of timer noise) and first-pass read-only triage via concise Materials. |

Two-hop handoff keeps non-leaf seats lean:

```text
human principal (<operator>#human) -> Chief Secretary / Deputy -> workshop secretary dispatch -> L1 Group Leader -> Leaf Worker
```

### 2. 4-Tier Deterministic Contract & Relative Pricing

Across all groups (including `core-business`), Leaders route leaf work by task shape and relative cost. `agy-neon-standard` is strictly non-leaf (Leaders and Secretary Deputies only):

| Cost | Tier | Template / Model | Use For |
| --- | --- | --- | --- |
| `1x` | Micro | `pi-light` (`deepseek-flash`) | Single-hop grep, watch, and status polling |
| `3x` | Light-Edit | `codex-light` (`gpt-6.2-sol`) ⇄ `agy-light` (`gemini-helium-medium`) | Spec-locked edits with known files and verification commands |
| `8x` | Standard | `agy-standard` (`gemini-helium-high`, default workhorse) | Multi-file implementation, refactors, integration work |
| `25x` | Heavy Standard | `codex-standard` (`gpt-6.3-astra`) | Heavy backend, concurrency, and deep root-cause analysis |

Ordinary leaves require explicit `--template` or `--model` and `--task-kind`. Standard/heavy investigate, micro implement/repair/verify, and codex-standard require `--tier-reason` with at least 12 trimmed characters.

Two context-lifecycle rules preserve quality, cache warmth, and quota:

- **Scout-first**: run a `1x` scout to produce a focused localization Material, then spawn a clean short-context `3x/8x` leaf with `--from-material`.
- **Native auto-compact & semantic retirement**: same-task leaves and resident seats rely on native Harness auto-compact (preserving warm prefix cache, seat identity, cron wake routes, and worktrees). One-shot leaves retire strictly on task semantic completion (`verify --settle`), and use `1x` `--watch-pr` / `--watch-ci` scouts instead of parking coding seats on CI loops.

### 3. `workshop scout` Fan-Out & PR/CI Watch

`workshop scout` launches ephemeral read-only `pi-light` agents with no worktree:

```sh
workshop scout --group <id> --title "Locate auth bug" --prompt "Find where token expiry is checked."
workshop scout --group <id> --title "Survey crates" --target crates/core --target apps/api --prompt "Summarize prompt composition."
workshop scout --group <id> --title "Watch PR 42" --watch-pr "owner/repo#42" --interval 60 --max-checks 20
```

Passing `--target` two or more times calls `POST /api/v1/groups/{id}/scouts/fanout` to run parallel targeted scouts. Passing `--watch-pr` (alias `--watch-ci`) spawns a read-only watcher that stops on green, deterministic failure, actionable review comment, or check limit.

### 4. Decoupled Channel Pipeline

External messaging channels isolate untrusted ingress from agent wake budgets and outbound publishing:

```text
Ingress -> Static Rules & 4-Tier Circuit Breaker -> Route (`allow_wake`) -> Draft Editorial Gate -> Chief Secretary Publish
```

- **Ingress**: incoming events are logged before routing (`workshop channel ingress list|show`).
- **Route**: routes default to `allow_wake: false` quarantine; only `--allow-wake` routes wake agents after passing 0-token static rules, quota-floor shedding, and the 4-tier sliding-window circuit breaker (`workshop channel circuit|rule|route`).
- **Draft Editorial Gate**: agents prepare outbound messages as drafts (`workshop channel draft create --from-material <id>`).
- **Chief Publish**: only the Chief Secretary publishes drafts to external channels (`workshop channel draft publish <channel> <draft-id>`).

## Core Commands

```sh
workshop org
workshop identity
workshop charter show
workshop group prompt [<group>] [--role leader|worker]
workshop group update --group <id> --scope "<scope>" --bylaws-file <path>
workshop secretary radar [--include-quota]
workshop secretary dispatch --to <group> --summary "<summary>" --from-material <id>
workshop interact create --title "<t>" --fact "<ctx>" --options "a,b" --route hierarchical
```

## Workspace Layout

```text
apps/api/          Rust daemon (`workshopd`)
apps/cli/          Rust command (`workshop`)
apps/web/          Svelte 5 Workbench
crates/            Domain types (`core`) and native services (`runtime`, `workspace`, `tls`, `store`, `channel`)
packages/          Shared TypeScript/Svelte libraries
tools/             Repository guard, installer, and uninstaller
embeds/chrome/     Manifest V3 Chrome extension bridge
skills/workshop/   Published platform skill and guides
```

See [AGENTS.md](AGENTS.md) for repository rules, conventions, and verification commands.
