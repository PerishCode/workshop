# Feishu Office & Broker CLI

Use `workshop channel feishu` for typed workspace operations across Docs, Wiki, Drive, Contact, Sheets, Bitable, Calendar, Task, Approval, and the controlled `api` escape hatch.

All subcommands accept optional `[CHANNEL]` or `--channel <name|uuid>` (defaulting to the single active Feishu channel or `WORKSHOP_DEFAULT_CHANNEL`) and `--as bot|user` (default `bot`).

## IM Read & Messaging

```sh
workshop channel im recall <channel> --message-id <om_...> [--fallback-archive]
```

Recalls are bot-owned, admin or Secretary/Operator controlled, audited as ephemeral status, and require ownership in the channel.

```sh
workshop channel feishu im chats [--channel <name|uuid>] [--query <keyword>] [--limit <n>]
workshop channel feishu im messages --chat-id <oc_...> [--limit <n>] [--start-time <ts>] [--end-time <ts>]
workshop channel feishu im threads --thread-id <omt_...> [--limit <n>]
workshop channel feishu im resources --message-id <om_...> --file-key <key> --type image|file --out <path>
workshop channel ingress list [--channel <name|uuid>] [--group <group_id>] [--limit <n>]
workshop channel ingress show <ingress_id>
workshop channel threads <channel> [--chat <oc_...>] [--thread <omt_...>] [--limit <n>]
workshop channel chat show <channel> <chat_id>
```

RBAC & rate-limit contract:
- Controlled `--as bot` IM read and ingress/thread read endpoints are open to all active Workshop members (Leaders and Workers across all groups) with zero credential exposure.
- Dual sliding-window limits apply to every non-Operator read caller: `25 req / 60s` per Session/Lease (`WORKSHOP_CHANNEL_READ_SESSION_LIMIT`) and `60 req / 60s` per Group (`WORKSHOP_CHANNEL_READ_GROUP_LIMIT`, window `WORKSHOP_CHANNEL_READ_WINDOW_SECS`). Exceeding either returns `429 Too Many Requests` with `Retry-After` and JSON `retry_after_secs`, recording a bounded `channel_read_rate_limited` security event.
- Outbound IM writes (`send`/`reply`/`edit`/`react`), `--as user` reads and writes, thread tag/profile mutations, and `feishu api` remain strictly restricted (`403`).

## Docs

```sh
workshop channel feishu docs get --document-id doc_123
workshop channel feishu docs fetch-markdown --document-id doc_123
workshop channel feishu docs blocks --document-id doc_123 --page-size 50
workshop channel feishu docs create --title "Design Note" [--folder-token fld_123]
workshop channel feishu docs append --document-id doc_123 --block-id blk_root --markdown "# Summary\n- item"
workshop channel feishu docs append --document-id doc_123 --block-id blk_root --markdown-file note.md
workshop channel feishu docs update --document-id doc_123 --block-id blk_1 --payload-json '{"update_text_elements":{}}'
```

`--markdown` and `--markdown-file` convert headings, paragraphs, bullet/ordered lists, quotes, and fenced code blocks to Docx blocks locally.

## Wiki

```sh
workshop channel feishu wiki spaces
workshop channel feishu wiki node --token wik_123 [--obj-type wiki]
workshop channel feishu wiki nodes --space-id sp_123 [--parent-node-token nd_1]
workshop channel feishu wiki create --space-id sp_123 --title "Runbook" [--obj-type docx]
```

`wiki node` attaches `dereferenced: { obj_type, obj_token }` automatically when the node resolves to an underlying Docx, Sheet, or Bitable object.

## Drive

```sh
workshop channel feishu drive list [--folder-token fld_123]
workshop channel feishu drive meta --doc-token doc_123 --doc-type docx
workshop channel feishu drive mkdir --name "Archive" [--folder-token fld_123]
workshop channel feishu drive upload --file report.pdf --parent-node fld_123
workshop channel feishu drive download --file-token file_123 --out ./report.pdf
workshop channel feishu drive permissions-list --token doc_123 --type docx
workshop channel feishu drive permissions-add --token doc_123 --type docx --member-type openid --member-id usr_123 --perm view
```

`drive permissions-add` requires Operator or Root Secretary Leader. `drive download --out` rejects traversal segments (`..`), empty paths, null bytes, and directories.

## Workspace Sugar

```sh
workshop channel feishu contact search --query alice
workshop channel feishu contact get --user-id usr_123
workshop channel feishu sheets info --spreadsheet-token sht_123
workshop channel feishu sheets read --spreadsheet-token sht_123 --range "Sheet1!A1:C5"
workshop channel feishu sheets write --spreadsheet-token sht_123 --range "Sheet1!A1:B1" --values-json '[["k","v"]]'
workshop channel feishu bitable tables --app-token app_123
workshop channel feishu bitable records --app-token app_123 --table-id tbl_123
workshop channel feishu bitable create --app-token app_123 --table-id tbl_123 --fields-json '{"title":"demo"}'
workshop channel feishu bitable update --app-token app_123 --table-id tbl_123 --record-id rec_123 --fields-json '{"status":"done"}'
workshop channel feishu calendar agenda --start-time 1700000000 --end-time 1700086400
workshop channel feishu calendar freebusy --time-min 2026-01-01T00:00:00Z --time-max 2026-01-02T00:00:00Z
workshop channel feishu task list [--completed false]
workshop channel feishu task get --task-guid tsk_123
workshop channel feishu task create --summary "Review spec"
workshop channel feishu approval list
workshop channel feishu approval get --approval-code apr_123
```

## Controlled API Escape Hatch & Broker Audits

```sh
workshop channel feishu api --method GET --path /open-apis/calendar/v4/calendars [--as bot|user] [--query k=v]
workshop channel broker rules <channel>
workshop channel broker audits <channel> [--limit 50]
workshop channel broker call <channel> --method GET --path /open-apis/task/v2/tasks [--as bot|user]
```

Security invariants:
- `feishu api` is restricted to Operator or Root Secretary Leader (`403` for all other callers).
- `/open-apis/auth`, `/open-apis/authen`, `/open-apis/application`, and `/open-apis/security_and_compliance` are permanently hard-blocked for all callers including Operator.
- `--as user` writes are non-delegable and return `403 user_identity_write_non_delegable` for deputies, workers, and business groups, recording a `channel_security_events` alert.
- Every broker allow and deny decision is persisted in SQLite (`channel_broker_audits`) without echoing tokens or secrets.

## Thread Tags, Chat Profiles & Search

```sh
workshop channel thread list <channel> [--chat-type p2p|group] [--q <keyword>] [--tag <tag>] [--limit 50]
workshop channel threads <channel> [--chat-type p2p|group] [--q <keyword>] [--tag <tag>] [--limit 50]
workshop channel thread tag <channel> <chat_id> --set release,oncall
workshop channel thread tag <channel> <chat_id> --add qa --remove release
workshop channel chat set <channel> <chat_id> [--kind project|review|alert|team] [--purpose "..."] [--tag <t>]... [--clear-tags] [--linked-group <group_id>] [--trust inferred|verified]
workshop channel chat show <channel> <chat_id>
```

`--chat-type` splits direct (`p2p`) and group (`group`) conversations. `--tag` matches thread `tags` and P2P `peer_profile.domains` case-insensitively. `--q` matches `chat_id`, `chat_name`, `peer_name`, `tags`, `purpose`, `chat_kind`, and P2P `peer_profile` (`name`, `nickname`, `handle`, `role`, `domains`). Verified chat profiles ignore `inferred` updates until explicitly updated with `verified`.
