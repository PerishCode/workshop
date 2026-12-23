# Coordinate and run work in the Workbench

## Host and group setup (outside a group)

Run `workshop setup` once, start with `workshop daemon up`, verify with `workshop daemon status` and `workshop harness list`, and sign in at `https://workshop.perish` (`workshop open`). Stop with `workshop daemon down` only after active work ends.

1. Inspect state: `workshop group list`, `workshop template list`, `workshop provider list`, `workshop preferences show|set --theme <system|light|dark>`.
2. Custom Codex providers: `workshop provider create|update|delete ...`, then `workshop template create --provider <name|id>`.
3. Create group: `workshop group create --title "<title>" --repo-root <repo> --base-branch <base> [--goal-file <path>] [--prompt-file <path>]`.
4. Slim group reads & scheduling shortcuts: `workshop group show <id>` defaults to slim mode (omitting retired agents/leases and `materials[].content`; pass `--include-materials` or `--full` to expand); `workshop group wake set --at <rfc3339|+4m|+30m>`; `workshop secretary pulse [--ack] [--no-quota]`; `workshop secretary dispatch create --body-file <path>`.

## Runtime environment (inside a group)

`workshopd` injects `WORKSHOP_GROUP_ID`, `WORKSHOP_AGENT_ID`, `WORKSHOP_AGENT_NAME`, `WORKSHOP_TEMPLATE_ID`, `WORKSHOP_API_URL`, `WORKSHOP_LEASE_TOKEN`, `WORKSHOP_CA_CERT`, plus attached worktree vars (`WORKSHOP_REPO_ROOT`, `WORKSHOP_BASE_BRANCH`, `WORKSHOP_WORKTREE_ROOT`, `WORKSHOP_WORKTREE_BRANCH`).

- Rust caches: for repos with `Cargo.toml`, `workshopd` auto-injects `CARGO_TARGET_DIR=<state_dir>/cache/cargo/<12-char-repo-hash>` when unset; opt out with `WORKSHOP_SHARED_CARGO_TARGET=0` (or `false`).
- Harness profile (`~/.config/workshop/profile`): defaults `AGY_CLI_AUTO_COMPACT_OVERRIDE=180K`; overrides apply per harness (`AGY_*`/`ANTIGRAVITY_*`/`GEMINI_*`, `CODEX_*`/`OPENAI_*`, or both).
- macOS TCC guardrail (`responsible_pid = workshopd`): agent subprocesses spawned via `workshopd -> --runtime-host` share `responsible_pid = workshopd`. Never run unconstrained `find ~`, scan `$HOME` top-level, or touch TCC honeypot paths (`~/Desktop`, `~/Documents`, `~/Downloads`, `~/Movies`, `~/Music`, `~/Pictures`, `/Volumes`); target explicit working roots (`~/Projects`, `~/.local/state/workshop`, `~/.config`).
- Read-only scout OS safety: never probe stateful OS admin tools with `--help` or run write-capable OS commands (`sfltool`, `tccutil`, `launchctl bootout/disable/remove`, `security delete/add/remove`, `pfctl`, `dscl`, `diskutil`, `defaults write/delete`); inspect usage with `man <cmd>` or source/docs instead.

## Worker loop

```sh
workshop board read --unread --ack
workshop task list --mine
workshop task list --open --brief
workshop task verify --task <id> --settle
workshop group show <id>
workshop task show <id>
workshop material show <id>
workshop material create --name <name> --kind <kind> --content-file <path>
workshop task submit --task <id> --summary "<result>" --material <material-id>
workshop board post --body "<handoff>" --mention Leader --wake
```

When blocked, post `@Leader` with `--wake` (or assign a `decide` task to `Leader`) and end your turn. Pure FYI, ack, and confirmation posts MUST NOT pass `--wake`.

## Charter, bylaws and prompts

The Workshop system prompt has two sections. The Workshop Charter gives the platform-wide operating rules. Group Bylaws give the current group's scope and working rules. Use these commands to read or update them.

```sh
workshop charter show
workshop charter set --body "<charter text>"
workshop charter set --body-file <path>
workshop group update --group <id> --scope "<scope>" --bylaws "<rules>"
workshop group update --group <id> --bylaws-file <path>
workshop group prompt [<group>] [--role leader|worker]
```

`--body` and `--body-file` are alternatives. The same applies to `--bylaws` and `--bylaws-file`. An empty `--scope ""` or `--bylaws ""` clears that value. `group prompt` without a role returns the full response. A role selects the corresponding leader or worker prompt.

Sessions report `in-sync` when their injected Charter and Bylaws revisions match the current revisions. They report `stale` after a revision changes. Updates take effect for new sessions and for `rebind`, while active turns continue without interruption.

Configuring a Secretary group with empty bylaws seeds the 4-tier default Secretary bylaws (`bylaws_rev = 1`), and prompt preview/composition falls back to them whenever stored bylaws are empty. See [architecture](architecture.md) for the full 4-tier model, patrol scheduling (`workshop group wake set --agent`), and 2-hop handoff rules.

## Leader loop and orchestration shortcuts

Use `dispatch` and `settle` to replace multi-call spawn/assign/verify/cleanup waves, and `workshop scout` (`pi-light`, zero-worktree ephemeral) for read-only investigation and verification across all groups including `core-business`:

```sh
workshop scout --group <id> --title "<t>" --prompt "<query>"
workshop scout --group <id> --title "<t>" --target <dir-a> --target <dir-b> --prompt "<query>"
workshop scout --group <id> --title "<t>" --watch-pr "<owner/repo#pr>" --interval 60 --max-checks 20
workshop dispatch --name <w> --branch <br> --title "<t>" --item P-1
workshop settle --task <id> --verdict "<ok>" --item P-1 --verify-cmd "<cmd>" --retire <w> --remove-worktree <path> --push
workshop workspace push [--repo-root <path>] [--branch <br>] [--remote origin] [--timeout 15]
```

Spawn ordinary leaves with explicit `--template` or `--model` and `--task-kind`. Micro `pi-light` handles single-hop grep/watch, light handles bounded edits or investigate, and standard/heavy investigate requires `--tier-reason`. Micro implement, repair, or verify and `codex-standard` also require `--tier-reason`. Never assign `agy-neon-standard` to ordinary leaf workers. Lower-level primitives remain available for custom steps. Before retiring a worktree, follow [finishing](finishing.md) and give concurrent writers [owned worktrees](worktrees.md).

## Project, item, and checkout surface

```sh
workshop project repo add --alias <name> --repo-root <path> --base-branch main
workshop item list --lane ready
workshop item create --title "<t>" --lane ready --priority p1 --repo-root <path> --base-branch main
workshop item verify --item P-1 --command "<cmd>" --passed true --head-sha <sha>
workshop item integrate --item P-1 --target-branch main --merge-sha <sha> [--push]
```

## Upgrades and browser inspection

- Upgrades: frontend/skills-only `node tools/install/bin/install.mjs --web-only`; native GUI only `node tools/install/bin/install.mjs --macos-only` updates `~/Applications/Workshop.app` without disrupting the daemon app; set `WORKSHOP_SKIP_MACOS_APP=1` to skip the native app in a full install; binary/API `pnpm -C tools/install start` then `workshop daemon upgrade --when-idle` (`--upgrade`). For blocked upgrades, `--force` feasibility, stale host locks, and session recovery, follow [daemon upgrades and recovery](../maintenance/upgrades.md).
- Browser (`workshop browser setup` to install extension): `status | tabs | navigate --url <u> | dom --selector main | console | network | screenshot --out <path> | reload` (`--tab <id>`).

## Valid enums and hard redlines

- `task create --kind`: `implement | verify | repair | decide | investigate`
- `material create --kind`: `brief | diff | report | evidence | log | note`
- `item --lane`: `backlog | ready | in_progress | in_review | done`; `--priority`: `p0 | p1 | p2`
- Keep lease tokens/credentials private; never interrupt or remove another owner's agent or worktree.

## Human decisions (`workshop interact`)

```sh
workshop interact create --title "<t>" --fact "<context>" --options "opt_a,opt_b" --route hierarchical --ttl 600 --on-timeout escalate
workshop interact create --title "<t>" --fact "<context>" --schema-file <json> --route hierarchical --ttl 600 --on-timeout escalate
workshop interact list --status pending
workshop interact show <id>
workshop interact get <id>
workshop interact exec <id> --env API_KEY=$.api_key -- <cmd>
workshop interact resolve <id> --payload '{"decision":"approve"}'
workshop interact escalate <id> --note "<why>"
workshop interact cancel <id>
```

- Put known context facts in `--fact` (read-only display); reserve `--options` / `--schema` for choices or defaulted parameters the recipient must decide.
- Omitting `--schema`, `--schema-file`, and `--options` defaults to `decision` (`approve | reject`) plus optional `note`.
- `--options "opt_a,opt_b"` generates a required `decision` enum (`1..=6` choices) plus optional `note` and conflicts with `--schema` / `--schema-file`.
- Explicit `--to secretary` / `--to leader` or `--route hierarchical` keeps that target and route even when `--priority critical` is set.

- Fields marked `writeOnly` or `format: "secret"` are collected in the Dockbar decision pod and never echoed to agents.
- Inject secrets blindly with `interact exec --env KEY=$.path -- <cmd>`; the CLI fetches the one-time secret (burning it on the daemon), runs `<cmd>` locally, and scrubs the literal from stdout/stderr.
- `interact get` prints the payload with secrets as `[REDACTED]`; never ask for or paste raw secrets.
- Unanswered decisions follow `--on-timeout`: `adopt_default | escalate | hold | expire`.
- `--route hierarchical` is an alias for `--route escalate`; use it for every upstream or human decision and never post a free-text `@operator` mention.
- Escalate only for resource blocks, risks you cannot assess, or suspected local incremental optimization.
- `task list --open` hides verified, settled and cancelled tasks; `--brief` replaces `summary` and `steps` with `summary_bytes`, `step_count` and `steps_done`. `task verify --settle` verifies and settles in one call. `group show`, `task show` and `material show` accept the id as a positional argument; `--group`, `--task` and `--material` still work.

## Channels (`workshop channel`)

```sh
workshop channel list
workshop channel create --name <name> [--kind feishu] [--mode ingress_only|ingress_and_delivery|paused] [--delivery-policy disabled|secretary_only] [--app-id <id>] [--bot-open-id <id>] [--admin-open-id <id>]
workshop channel show <channel>
workshop channel onboard <channel> [--ttl <secs>] [--title "<title>"]
workshop channel pause|resume|retire <channel>
workshop channel route list <channel>
workshop channel route add <channel> --group <group> [--chat-filter any|p2p|group] [--chat-id <id>]... [--sender-id <id>]... [--require-mention] [--feed-mode post_and_wake|post_only] [--ack-onit] [--allow-wake] [--disabled]
workshop channel route update <channel> --route <id> [--group <group>] [--chat-filter any|p2p|group] [--chat-id <id>|--clear-chat-ids] [--sender-id <id>|--clear-sender-ids] [--require-mention <bool>] [--feed-mode post_and_wake|post_only] [--ack-onit <bool>] [--allow-wake <bool>] [--enabled <bool>]
workshop channel route remove <channel> --route <id>
workshop channel circuit show <channel>
workshop channel circuit set <channel> [--mode open|auto|close] [--per-sender-limit <n>] [--per-chat-limit <n>] [--per-channel-limit <n>] [--global-limit <n>] [--cooldown <secs>] [--quota-floor <pct>] [--degrade-reply "<text>"|--clear-degrade-reply] [--quarantine-reply "<text>"|--clear-quarantine-reply] [--reply-cooldown <secs>]
workshop channel circuit open|auto|close <channel>
workshop channel rule list <channel>
workshop channel rule add <channel> [--action static_reply|drop_silent|pass_to_breaker] [--priority <n>] [--prefix "<cmd>"] [--keyword "<kw>"] [--reply-text "<text>"] [--card-json '<json>'] [--cooldown <secs>] [--chat-type p2p|group] [--chat-id <id>] [--sender-id <id>] [--disabled]
workshop channel rule update <channel> --rule <id> [--priority <n>] [--enabled <bool>] [--prefix "<cmd>"|--clear-prefix] [--keyword "<kw>"|--clear-keyword] [--action <kind>] [--reply-text "<text>"] [--card-json '<json>'] [--cooldown <secs>]
workshop channel rule remove <channel> --rule <id>
workshop channel ingress list [--channel <name|uuid>] [--group <group>] [--limit <n>]
workshop channel ingress show <ingress-id>
workshop channel office doc-get|doc-raw|doc-blocks [--channel <ch>] --document-id <id>
workshop channel office doc-create|doc-append|doc-update [--channel <ch>] ...
workshop channel office wiki-spaces|wiki-nodes|wiki-get|wiki-create [--channel <ch>] ...
workshop channel office drive-list|drive-meta|drive-mkdir|drive-upload|drive-download [--channel <ch>] ...
workshop channel office raw [--channel <ch>] --payload '<office-action-json>'
workshop channel draft create [<ch>] --from-material <id> [--chat-id <id>|--open-id <id>] [--title "<t>"]
workshop channel draft list [<ch>] [--status <st>] [--limit <n>]
workshop channel draft show|publish <ch> <draft-id>
workshop channel draft discard <ch> <draft-id> [--reason "<why>"]
workshop channel broker rules [--channel <ch>]
workshop channel broker call [--channel <ch>] --method <GET|POST|PUT|PATCH|DELETE> --path <open-apis-path> [--query k=v]... [--body '<json>'|--body-file <path>] [--idempotency-key <key>] [--scope <scope>]...

Use Card v2 templates for structured channel updates. See [cards](../channel/cards.md).
```

`<channel>` accepts positional `<NAME|UUID>` or `--channel <NAME|UUID>`; `ingress show` accepts positional `<INGRESS_ID>` or `--ingress <UUID>`. Routes default to `allow_wake: false` (default quarantine); only routes with `--allow-wake` wake agents after passing 0-token static rules, quota-floor shedding (`25%` default), and the 4-tier sliding-window circuit breaker. Outbound messages flow through the Draft Editorial Gate (`draft create` -> Chief Secretary `draft publish`); see [architecture](architecture.md).

### Group spinout

Create an independent group from an existing agent with `workshop group create --title "New mission" --fork-from <SOURCE_AGENT_ID> --prompt "Mission" --wake`. The fork receives new group, agent, lease, board, task, interaction queues, and an isolated default directory. Use `--cwd` or `--repo-root` when an explicit checkout is required.

`workshop group spinout --title "New mission" --fork-from <SOURCE_AGENT_ID> --prompt "Mission" --wake` is the single-entry shortcut. The API response includes `fork.source_group_id`, `fork.source_agent_id`, and `fork.fork_mode`. Fork history is read-only context for the new leader.

### Group labels and periodic blindspot inspection

Tag groups with normalized labels (`[a-z0-9][a-z0-9:_-]{0,31}`, max 16 per group, e.g. `resident`, `ephemeral`, `inspect:auto`, `domain:warehouse`):

```sh
workshop group create --title "<title>" --label resident --label inspect:auto
workshop group update --group <id> --label resident --unlabel ephemeral
workshop group list --label resident
workshop secretary inspect --group <name|uuid> [--force]
workshop secretary inspections [--limit 10]
```

Active L1 groups labeled `resident` or `inspect:auto` are periodically audited by an ephemeral read-only inspector inside the Secretary group (0-token eligibility gate: non-draining, interval elapsed — default `4h` / `WORKSHOP_INSPECT_INTERVAL_SECS`, no running inspection, new Turn/Task activity since last inspection, and live quota >= 25%). Completed findings are saved as `blindspot-inspection` Materials in the Secretary group and surfaced in `secretary pulse` (`recent_inspections`).

### Agent routing and board discipline

- **4-tier contract & relative pricing**: `1x` Micro (`pi-light`) single-hop grep/watch; `3x` Light (`codex-light` ⇄ `agy-light`) bounded edits and reasoning investigate; `8x` Standard (`agy-standard`) multi-module work; `25x` Heavy (`codex-standard`) heavy surgery. `agy-neon-standard` is strictly non-leaf.
- **Scout-first & natural auto-compact**: split via `1x` scout -> localization Material -> `--from-material` into a clean short-context `3x/8x` leaf. Same-task leaves and resident seats rely on native Harness auto-compact (preserving warm prefix cache, identity, and wake routes); one-shot leaves retire strictly on task semantic completion (`verify --settle`), and use `1x` `--watch-pr` / `--watch-ci` scouts instead of parking coding seats on CI loops.
- **Zero-noise board discipline**: pure FYI, ack, and confirmation posts MUST NOT pass `--wake`; reserve `--wake` for actionable handoffs, assignments, and blockers.

## GUI bridge

Use `workshop gui status` to inspect connected self-vision clients. The `windows`, `tree`, `screenshot`, `navigate`, `act`, `logs`, `perf`, and `relaunch` commands send platform-neutral requests to the connected client. Add `--platform <os>` or `--session <id>` when more than one client is connected. Screenshot output requires `--out <path.png>`.
