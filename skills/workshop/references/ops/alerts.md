# Internal Alerts

Workshop emits stateful control-plane alerts for runtime anomalies and unreplied channel ingress. Alerts deduplicate by fingerprint, honor a cooldown window, escalate on severity increases, and resolve silently without posting extra board messages.

## Alert Kinds

| Kind | Trigger | Default Thresholds |
|---|---|---|
| `tool_call_oversized_args` | Serialized tool invocation payload exceeds byte limit | Warn `16384B`, High `49152B` |
| `tool_call_repeated_prefix` | Consecutive identical normalized tool/command prefix | Warn `4`, High `8` |
| `channel_ingress_unreplied` | Woken channel ingress without final outbound reply | Warn `300s`, High `max(3*sla, 900s)` |
| `channel_live_status_stalled` | Channel live status card entered fallback state | High |

## Environment Overrides

- `WORKSHOP_ALERT_TOOL_ARGS_WARN_BYTES` (default `16384`)
- `WORKSHOP_ALERT_TOOL_ARGS_HIGH_BYTES` (default `49152`)
- `WORKSHOP_ALERT_TOOL_PREFIX_WARN` (default `4`)
- `WORKSHOP_ALERT_TOOL_PREFIX_HIGH` (default `8`)
- `WORKSHOP_ALERT_INGRESS_SLA_SECS` (default `300`)

## Routing

Alerts notify a single live member of the Root Secretary group:

- **Channel alerts** (`channel_ingress_unreplied`, `channel_live_status_stalled`):
  1. `channel.alert_agent_id` when it is a live non-leader Secretary deputy
  2. Live Secretary deputy tagged `secretary:envoy`
  3. Live Secretary deputy tagged `domain:diplomacy`
  4. Fallback to Secretary `system:leader` only when no matching deputy is live
- **Runtime alerts** (`tool_call_oversized_args`, `tool_call_repeated_prefix`):
  1. Latest dispatch issuer for a non-Secretary source group (live non-leader deputy, not self)
  2. Live Secretary deputy tagged `domain:platform` (excluding the source agent)
  3. Fallback to Secretary `system:leader` only when no matching deputy is live

## Storm Prevention

- Matching `firing` fingerprints increment `occurrences`, refresh evidence and summary, and escalate severity when higher.
- Notifications send only on first fire, after `cooldown_secs` (`900s`), or on severity escalation (`warn -> high`).
- Evidence JSON in notifications is truncated to `<= 512` bytes.
- Clean turn completion, streak breaks, and outbound non-ephemeral replies resolve matching alerts silently.

## CLI

Access requires Operator credentials or an active Root Secretary group member lease (`403` otherwise):

```sh
workshop alert list --state firing --limit 20
workshop alert list --kind tool_call_repeated_prefix --cursor <alert_id>
workshop alert show <alert_id>
workshop alert resolve <alert_id> --reason "handled"
```
