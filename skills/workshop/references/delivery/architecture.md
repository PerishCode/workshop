# Workshop Architecture

This guide documents the three architectural pillars that govern Workshop Charter rev 7, Secretary bylaws, scouting, and external channel delivery.

## 1. 4-Tier Secretary Organization & 2-Hop Handoff

When a Secretary group is configured (`workshop secretary config --group <name|uuid>` or `PATCH /api/v1/settings/secretary`) with empty bylaws, Workshop seeds the generic 4-tier default bylaws and sets `bylaws_rev = 1`. Prompt preview and live session composition fall back to the same default bylaws whenever `is_secretary` is true and stored bylaws are empty.

1. **Chief Secretary (`system:leader`, high-reasoning front desk)**
   - Sole 1-3 min human chat surface for the human principal (`<operator>#human`).
   - Sole external Channel editorial publisher (`channel draft` review and controlled publish gate via the default active channel bot).
   - Never runs leaf code checks, scripts, or cron alarms directly.
2. **Domain Deputies (`secretary:deputy` + `domain:<slug>`, high-reasoning non-leaf)**
   - Coordinate within assigned domains in `<=5` steps per turn with zero inline leaf execution.
   - Enforce cross-group single-writer locks and inspect `last_human_at` before dispatch or acceptance.
   - Delegate work 2-hop via `workshop secretary dispatch` (preferring `when_idle` with `auto_deliver`).
3. **Efficiency / Quota Deputy (`secretary:deputy` + `domain:efficiency`)**
   - Govern domain-agnostic flow bottlenecks: empty wakes, resend tax, and context-bloat audits.
   - Steward multi-subscription quota pool sweet spots across routing tiers without editing repository code directly.
4. **Light Scouts / Patrols (`pi-light` / `workshop scout`)**
   - Own scheduled `workshop group wake set --agent` patrols so the Chief Secretary stays free of timer noise.
   - Perform first-pass read-only triage and hand off concise Materials to Deputies and Leaders.

Two-hop flow:

```text
<operator>#human -> Chief Secretary / Deputy -> workshop secretary dispatch -> L1 Group Leader -> Leaf Worker
```

## 2. 3-Tier Deterministic Contract & Scout-First Hygiene

All groups (including `core-business`) route leaf seats deterministically by task shape and relative cost. `agy-neon-standard` is strictly reserved for non-leaf Leaders and Secretary Deputies.

| Relative Cost | Tier | Model / Template | Scope |
| --- | --- | --- | --- |
| `1x` | Scout | `workshop scout` (`pi-light`, zero-worktree ephemeral) | Blind read-only exploration with unknown coordinates, parallel fan-out, PR/CI watching |
| `1x` | Check | `pi-check` (`deepseek-flash`, medium, read-only) | Known-coordinate checklists, PR diff gate scans, YAML/SQL/config audits, CI log triage, read-only verify, Material synthesis (no 3-file scout cap) |
| `3x` | Light-Edit | `codex-light` (`gpt-6.2-sol`) ⇄ `agy-light` (`gemini-helium-medium`) | Spec-locked edits with known files and verify commands |
| `8x` | Standard | `agy-standard` (`gemini-helium-high`) ⇄ `codex-sol-standard` (`gpt-6.2-sol`, high) | Multi-file implementation, refactors, debugging, reviews, integration work (pool-balanced by live 7d quota) |
| `25x` | Heavy Standard | `codex-standard` (`gpt-6.3-astra`) | Heavy backend, concurrency, and deep root-cause analysis (requires `--tier-reason`) |

Context-hygiene contract:

- **Known-coordinate routing**: reserve `1x` scouts strictly for blind exploration with unknown file, PR, or API coordinates and for `--watch-pr` / `--watch-ci` watching. When explicit coordinates are known, including a PR URL, exact file paths, Material UUID, or API endpoint, Leaders MUST dispatch a single-hop `3x`/`8x` worker directly to completion instead of inserting a `1x` scout that adds an extra `25x` Leader relay turn. Use `--from-material` when a scout produces the localization Material required for a fresh leaf.
- **Native auto-compact & semantic retirement**: same-task leaves and resident seats rely on native Harness auto-compact (preserving warm prefix cache, seat identity, cron wake routes, and worktrees). One-shot leaves retire strictly on task semantic completion (`verify --settle`), and delegate polling to `1x` `workshop scout --watch-pr` / `--watch-ci` instead of parking coding seats on CI loops.
- **Fan-out**: pass `--target` two or more times to split parallel read-only exploration across targets:

```sh
workshop scout --group <id> --title "Survey modules" --target crates/core --target apps/api --prompt "Summarize prompt flow."
workshop scout --group <id> --title "Watch PR 42" --watch-pr "owner/repo#42" --interval 60 --max-checks 20
```

## 3. Decoupled Channel Pipeline

External messaging channels separate inbound untrusted traffic from outbound editorial publishing:

```text
Ingress -> Static Rules & 4-Tier Circuit Breaker -> Route (`allow_wake`) -> Draft Editorial Gate -> Chief Publish
```

- **Ingress**: persist raw events before evaluation (`workshop channel ingress list|show`).
- **Protection & Routing**: routes default to `allow_wake: false` quarantine. Only `--allow-wake` routes wake agents after passing 0-token static rules, quota-floor shedding (`25%` default), and the 4-tier sliding-window circuit breaker (`workshop channel circuit|rule|route`).
- **Draft Editorial Gate**: workers and deputies stage outbound messages as drafts (`workshop channel draft create --from-material <id>`).
- **Chief Publish**: only the Chief Secretary approves and publishes drafts via `workshop channel draft publish <channel> <draft-id>` (or discards via `draft discard`).

## Identity & Escalation Invariants

- Human principal tag uses `HUMAN_TAG` (`<operator>#human`); agent seats use `<seat>#agent`. Query live topology with `workshop org` and `workshop identity`.
- Escalations follow `Worker -> Leader -> Secretary -> human principal` through `workshop interact create --route hierarchical`.
- Pure FYI, ack, and confirmation board posts must never pass `--wake`.
