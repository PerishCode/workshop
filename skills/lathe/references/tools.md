# Tools and guardrails

`lathe` exposes deterministic workspace tools and optional HTTP control-plane tools.

## Workspace tools

- `read_files`: reads one file or a batch of files concurrently with line numbers and optional line ranges.
- `search_code` and `list_files`: pure-Rust regex/literal search and file discovery ignoring `.git`, `node_modules`, `target`, and `.build`.
- `edit_file`: applies an exact unique substring replacement, falling back to line-ending and trailing-whitespace normalized matching; misses return structured candidate ranges and context snippets.
- `write_file`: writes file contents inside the allowed write root.
- `bash`: spawns commands in an isolated Unix process group (`process_group(0)`), enforcing timeouts and executing `killpg` (`SIGTERM` then `SIGKILL`) on timeout or cancel.

## Overflow spill

Tool outputs exceeding `16 KiB` or `300` lines spill to `<base_dir>/scratch/tool-<call_id>.txt` and return a structured head-and-tail excerpt with the exact spill path.

## Pre-flight guardrails

- Read-only seats omit `edit_file` and `write_file` from advertised tool schemas and reject direct execution.
- Write operations resolve canonical paths and hard-reject targets outside the assigned `worktree_root`.

## Control-plane tools

Over HTTPS using seat environment credentials (`WORKSHOP_API_URL`, `WORKSHOP_LEASE_TOKEN`, `WORKSHOP_CA_CERT`, `WORKSHOP_GROUP_ID`, `WORKSHOP_AGENT_ID`):

- `workshop_board_read` / `workshop_board_post`
- `workshop_material_get` / `workshop_material_create`
- `workshop_task_submit`
- `workshop_interact_create`
