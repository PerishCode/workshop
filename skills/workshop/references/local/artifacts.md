# Place local material by its purpose and lifetime

Follow these routing rules for local files produced during delivery, document, and inspection workflows, while honoring native tool contracts and explicitly requested output paths.

## Choose the destination before writing

| Material | Destination and exit |
|-|-|
| Small intermediate results | Keep in memory or a pipeline; summarize without saving raw responses. |
| One-off scripts, query dumps, comparisons, validation outputs | Use one task-scoped system temporary directory (or an active owned worktree when required), then remove exact disposable files at handoff. |
| Reusable implementation or tooling | Place in its owning versioned repository through normal review and validation. |
| Accepted findings and delivery evidence | Keep concise decisions, exact commits/refs, and validation in the delivery record; place genuinely needed large artifacts in the established destination. |
| Active tool or operation state | Use the native documented store only when a named reader consumes it for resumption, replay, or operation; retire through that workflow. |
| Rebuildable dependencies and downloads | Reuse existing machine caches and public configuration so shared downloads survive worktree retirement. |

Check existing machine caches and tool profiles before adding per-task dependency copies.

## Keep only what has a continuing use

- Record owner, consumer, next action, and exit condition for any material retained across a handoff, and re-verify at the next handoff.
- When an explicit small recovery index is requested, keep one authoritative index with minimal continuation steps and retire it once references clear.
- Prefer reproducible context (Git commits/refs, delivery record decisions, fresh checks) over raw output archives.
- When the user authorizes discarding historical material or unfinished edits, honor that exact scope without extra backups, record the boundary in the handoff, and preserve Git refs.

## End cleanly with local files accounted for

1. Move durable source and evidence into their proper destinations, then remove the execution's disposable temporary files after checking active readers and shared ownership.
2. Report remaining local paths only when consequential, stating purpose, consumer, next action, and exit condition.
3. Keep cleanup plans in memory, in the handoff, or in a task-scoped temporary file unless a native tool requires persisted state.
4. For broader cleanup requests, inventory only the requested scope, establish discovery coverage (physical scope, Git registration relationships, and limits) for whole-worktree inventories, and separate disposable task output, valid tool state, and unresolved source/runtime data.

## Hard redlines

- Never invent permanent task folders under `~/.local/state`, install snapshots, or hidden home directories, or create parallel retention registries and cleanup archives.
- Never purge installed skills, provider credentials, active tool plans/locks, unrelated application data, or a reader's source checkout.
