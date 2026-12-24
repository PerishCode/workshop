# RPC protocol and lifecycle

`lathe --mode rpc` reads one JSON object per line from `stdin` and writes one JSON object per line to `stdout`, flushing every event frame immediately.

## Provider configuration

When `<agent-dir>/models.json` exists, `lathe` loads the named `--provider` (or the default entry):

```json
{
  "providers": {
    "default": {
      "baseUrl": "https://api.example.com/v1",
      "api": "openai-completions",
      "apiKey": "$WORKSHOP_PI_API_KEY",
      "models": [{ "id": "model-id", "contextWindow": 128000, "maxTokens": 16384 }]
    }
  }
}
```

Leading `$VAR` or `${VAR}` values in `apiKey` expand from the process environment. Without `models.json`, `lathe` reads `LATHE_BASE_URL`, `LATHE_WIRE_API`, `LATHE_MODEL`, and standard API key variables.

## Inbound commands

| Command | Payload | Behavior |
|-|-|-|
| `get_state` | `{ id, type }` | Returns `sessionFile`, `sessionId`, and `model.{id,contextWindow}`. |
| `prompt` | `{ id, type, message }` | Starts a turn; prompts beginning with `/compact` trigger compaction instead of chat. |
| `steer` | `{ id, type, message }` | Queues a user note drained atomically before the next model request. |
| `clear_queue` | `{ id, type }` | Clears queued steers before cancellation. |
| `compact` | `{ id, type, instructions? }` | Runs LLM-backed compaction and writes a `compaction` checkpoint. |
| `abort` | `{ id, type }` | Cancels active SSE streams and terminates active tool process groups. |
| `shutdown` | `{ id, type }` | Replies `success: true` and exits cleanly. |

## Outbound events

- `agent_start` / `agent_settled` (`aborted: bool`) bracket every turn.
- `message_update` streams `assistantMessageEvent.type` (`text_delta`, `thinking_delta`, `text_end`).
- `tool_execution_start` / `tool_execution_end` report tool invocations, byte sizes, and errors.
- `auto_retry_start` reports bounded retries with attempt count and error summary.
- `compact_start` / `compact_end` report compaction checkpoints with `preTokens`, `postTokens`, `summary`, and `keptFromEntryId`.
- `turn_end` carries `message.usage` (`input`, `cacheRead`, `output`, `totalTokens`, `used`, `contextWindow`) or `stopReason: "error"`.

## Control-plane environment

When running under a supervisor, HTTP control-plane tools authenticate solely through standard environment variables:

- `WORKSHOP_API_URL`
- `WORKSHOP_LEASE_TOKEN`
- `WORKSHOP_CA_CERT`
- `WORKSHOP_GROUP_ID`
- `WORKSHOP_AGENT_ID`
- `WORKSHOP_PI_COMPACT_THRESHOLD` / `LATHE_COMPACT_THRESHOLD` (integer or `180K` / `240K` suffix)
