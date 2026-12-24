# Context compaction

`lathe` performs real LLM-backed context compaction with append-only `.jsonl` checkpoints so long sessions remain bounded without losing exact task state.

## Triggers

1. **Slash command**: any user prompt starting with `/compact` (with optional trailing custom instructions) is intercepted natively and never sent as ordinary chat text.
2. **RPC command**: `{"id":"...","type":"compact","instructions":"..."}` runs compaction directly.
3. **Automatic threshold**: before every turn start and between every tool round, `lathe` checks `max(estimated_tokens, reported_context) >= effective_threshold`, where:
   - `window_cap = contextWindow * safety_ratio` (default `0.80`)
   - `effective_threshold = min(configured_threshold, window_cap)` when both are set, otherwise the configured value or `min(window_cap, 180000)`.

## Pairing-safe split

Compaction preserves the most recent tail messages while walking backward to keep every `assistant(tool_use)` paired with its matching `tool_result` entries across all wire dialects.

## Checkpoint format

Older messages are summarized by the active model using a structured prompt combining custom instructions with mandatory preservation of active goals, open decisions, task states, exact UUIDs (`TaskId`, `MaterialId`, `InteractionId`), paths/worktrees, branch names, commit SHAs, and verdicts. The summary is enclosed in `<CONTEXT_SUMMARY>...</CONTEXT_SUMMARY>` and appended to the session log as:

```json
{
  "type": "compaction",
  "id": "<uuid-v7>",
  "ts": "<rfc3339>",
  "summary": "<CONTEXT_SUMMARY>...</CONTEXT_SUMMARY>",
  "kept_from_entry_id": "<entry-id-or-null>",
  "pre_tokens": 12000,
  "post_tokens": 800
}
```

## Resume and fork reconstruction

Full history stays on disk for auditing. On `--session` resume or fork load, `lathe` finds the latest `compaction` record and reconstructs active model messages strictly from that checkpoint forward (plus the kept tail starting at `kept_from_entry_id` and any subsequent messages).

After compaction completes, `lathe` emits `compact_end` and a reduced usage frame so downstream context monitors immediately observe the lowered footprint.
