# Daemon upgrades and recovery

Use this runbook when installing new `workshopd` / web builds, diagnosing a stalled graceful upgrade (`queued` / `draining`), deciding whether `--force` is safe, or recovering orphaned runtime hosts and stopped sessions.

## Upgrade modes

| Mode | Command | Runtime host | When to use |
|---|---|---|---|
| Web & skills only | `node tools/install/bin/install.mjs --web-only` | Untouched | Frontend or skill edits without Rust binary changes. |
| Hot binary upgrade | `workshop daemon upgrade --no-wait` | Kept alive (`hot_attach`) | `hot_upgrade_ready: true` (matching protocol version and live host link). Active turns continue uninterrupted. |
| Graceful cold upgrade | `workshop daemon upgrade --when-idle` | Restarted at idle | `hot_upgrade_ready: false` (e.g., `PROTOCOL_VERSION` bump) or `--restart-host`. Saves handoff and auto-resumes active agents once `busy_agents == 0`. |
| Force cold upgrade | `workshop daemon upgrade --restart-host --force` | Restarted immediately | Only after passing the force-upgrade feasibility check below or when the host link is dead. |

## Diagnose a blocked graceful upgrade

Never assume `upgrade_state: "queued"` or `"draining"` means a crash. Inspect live state first:

1. Check daemon health and protocol match:
   ```sh
   workshop daemon status --json
   ~/.local/bin/workshopd --print-protocol-version
   ```
   - `runtime_protocol_version` != on-disk `--print-protocol-version` explains why `hot_upgrade_ready` is `false` and why `--upgrade` fell back to `--when-idle`.
2. Verify whether `busy_names` are actively progressing or frozen:
   - Poll `workshop daemon status --json` 5–10s apart and confirm `event_seq` advances.
   - Check socket health: `lsof ~/.local/state/workshop/runtime.sock` must show both listener and connected client FDs.
   - Inspect open turns and recent events in `~/.local/state/workshop/workshop.db` if `event_seq` looks flat.
3. Classify the state:
   - **Actively draining (`status: "ready"`, `event_seq` advancing)**: workers are genuinely executing turns. Note that while `upgrade_state` is `queued` or `draining`, `draining()` pauses inbox dispatch to other idle agents. Either wait for `busy_agents == 0`, run `workshop daemon upgrade --cancel` to resume inbox flow immediately, or evaluate `--force`.
   - **Frozen / degraded (`status: "degraded"` or `event_seq` stuck with dead socket)**: completion events can never arrive, so `--when-idle` will never fire. Proceed to force upgrade and host recovery.

## Force-upgrade feasibility checklist

Before running `workshop daemon upgrade --restart-host --force`:

1. **Inspect each agent in `busy_names`**:
   - **Safe to interrupt**: stalled turns, read-only exploration, or idempotent verification runs.
   - **Prefer waiting or `--cancel` first**: active code edits/commits, builds/pushes, DB migrations, or deployments. Interrupting mid-turn leaves uncommitted changes in that worker's worktree that must be checked after resume.
2. **Check host connectivity**:
   - **Connected (`status: "ready"`)**: `--restart-host --force` executes `save_handoff` -> `shutdown_host` -> exec new `workshopd` -> spawn new `runtime-host` -> `recover` (auto-resuming active agents with saved `thread_ref` and queued inboxes).
   - **Disconnected (`status: "degraded"` or legacy binary)**: old `workshopd` cannot send `ShutdownHost` over the dead socket, so the stale `runtime-host` may remain alive holding `runtime-host.lock` and handoff auto-resume may not run.

## Recovery procedures

### Orphaned `runtime-host` holding lock

Symptom: `daemon.log` repeats `runtime host exited early: exit status: 1` and `runtime-host.log` logs `AlreadyExists: runtime host already running`.

1. Locate the stale host process: `ps -ef | grep '/.local/bin/workshopd'`.
2. Stop it cleanly: `kill -TERM <stale_host_pid>` and wait for exit.
3. Bring the daemon up: `workshop daemon up`.
4. Verify `workshop daemon status --json` reports `status: "ready"`, expected `runtime_protocol_version`, and `hot_upgrade_ready: true`.

### Bulk resume stopped sessions

Symptom: Workbench shows `Session is stopped. Start a new session to resume.` after an ungraceful restart or lock conflict.

1. List non-retired agents in active groups whose `active_lease` is null.
2. Resume each with preserved thread context (bounded concurrency, e.g., `xargs -P 4`):
   ```sh
   workshop agent rebind --group <group_id> --agent <agent_id> --resume --json
   ```
   Fall back to omitting `--resume` only if the agent has no prior `thread_ref`.
3. Confirm `active_agents` count and clean logs in `workshop daemon status --json` and `~/.local/state/workshop/daemon.log`.

## Continuous optimization loop

After any non-trivial upgrade stall or forced recovery, check whether a platform improvement is warranted and record it via [workflow feedback](feedback.md):

- Repeated `queued` starvation of idle groups during long worker turns.
- Protocol version bumps that lack automatic stale-host eviction or clear UI guidance.
- Leftover test `workshopd --runtime-host` processes or noisy `409` retries under concurrent load.
