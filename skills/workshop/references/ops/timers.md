# Self-Service Timers

Control-plane timers schedule bounded, quota-aware wake-ups through `workshop timer` without shell sleeps or runaway polling loops.

## Commands

```bash
workshop timer set --after 15m --prompt "check rollout status"
workshop timer set --at 2026-12-24T18:00:00+08:00 --prompt "verify backup job"
workshop timer set --every 10m --max-runs 6 --active-hours 09:00-22:00+08:00 --prompt "poll build state"
workshop timer list [--group <id>] [--all] [--include-inactive]
workshop timer cancel <timer_id>
```

Duration syntax accepts compound integers with `d`, `h`, `m`, and `s` units (for example `90s`, `10m`, `1h`, `2h30m`). Schedule flags `--after`, `--at`, and `--every` are mutually exclusive.

## Access Control

- **Operator**: may create, list, and cancel timers for any group.
- **Root Secretary leader or `secretary:deputy`**: omitting `--group` targets their own seat in the Secretary group; passing `--group <id>` targets that group's live leader.
- **Group `system:leader`**: may create, list, and cancel timers only for their own group; cross-group access returns `403`.
- **Leaf workers**: cannot schedule or cancel timers (`403`, code `timer_leaf_forbidden`); escalate to the group Leader instead.

## Guardrails

1. **Minimum interval floor**: one-shot delays must be between `60s` and `30d`; recurring intervals must be at least `10m` and require `--max-runs` in `1..=24`.
2. **Per-group concurrency cap**: at most `3` active timers per group (`409`, code `timer_concurrency_limit`). Cancel or reuse an existing timer before adding another.
3. **Quota floor and active hours**: before firing, `workshopd` checks remaining quota for the target harness pool against `WORKSHOP_TIMER_QUOTA_FLOOR_PCT` (default `20.0`, `0` disables). When below floor, the timer defers without incrementing `run_count` or waking the agent. Outside `--active-hours`, firing shifts to the next window opening.
4. **Lifecycle auto-cleanup**: reaching `max_runs` marks a timer `completed`; retiring the target agent or group marks active timers `expired` immediately and defensively during scheduler ticks.

## Delivery Format

When a timer fires, `workshopd` persists the updated run state first, posts a system board event (`timer_fired`), and wakes only the target seat:

```xml
<workshop-system event="timer_fired" timer_id="..." run="1/3" kind="recurring">
prompt text
</workshop-system>
```
