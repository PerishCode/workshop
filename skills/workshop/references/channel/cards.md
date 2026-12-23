# Card v2 templates

Use plain text for a short chat update of one or two sentences. Use a template when readers need a scanable summary, a decision, a diagnosis, or a progress trajectory.

Pass `--card-template` and either `--template-data` or `--template-data-file` to `channel im send`, `reply`, or `patch-card`. Template data is JSON.

## Digest

```json
{"title":"Release summary","summary":"Three items completed","items":[{"status":"ready","title":"Build","summary":"Artifact is available"}],"details":"Optional supporting detail"}
```

## Decision

```json
{"title":"Choose a rollout","context":"Select one rollout path.","options":[{"label":"Canary","title":"Small first step","summary":"Limits exposure","recommended":true,"risk":"Requires monitoring"}],"reply_hint":"Reply with the label."}
```

## Diagnosis

```json
{"title":"Service diagnosis","verdict":"Recovered","root_cause":"Expired connection","action_plan":"Renew and retry","evidence":"Optional evidence"}
```

## Status

```json
{"title":"Work status","stage":"Verification","stages":[{"label":"Prepare","state":"done","at":"10:00"},{"label":"Verify","state":"active","detail":"Running checks"}],"footer":"Optional note"}
```

Templates render Card JSON 2.0 with a root header and a root body. Details and evidence use a collapsed panel.

Routes with `--live-status` open a zero-token status card (`处理进度`) for routed wake events with default Chinese stages (`已收到，正在读取上下文` -> `正在核实问题与关联信息` -> `已转交专项组深入排查` -> `内部核查已完成，正在等待确认`) and a local-time `HH:MM 更新` stamp. Advance it with `workshop channel im progress --ingress ID --label "正在核查关联记录" [--eta "2~3 分钟"] [--channel CHANNEL]` (also supports legacy `workshop channel im status CHANNEL --ingress ID --stage "..."`) and pass `--source-ingress ID` to secretary dispatches so specialist completion and hierarchical approvals sync progress and wake the responsible envoy. Use `--overwrite-ingress ID` on `im send`, `im reply`, or `draft create` to morph the open card into the final response.

## Intake (one-time sensitive form)

Use `workshop channel intake create` to send a Card JSON 2.0 form that collects structured inputs and seals `secret` fields directly into the AEAD `interaction_secrets` vault (never persisted in chat bubbles, ingress logs, deliveries, or LLM context):

```bash
workshop channel intake create <channel> \
  --to-chat oc_sample \
  --target-open-id ou_alice \
  --title "Provision deploy credentials" \
  --summary "One-time credential handoff" \
  --field "user:text:Username:required" \
  --field "env:select(staging|prod):Environment:required" \
  --field "ssh_key:public_key:SSH Public Key:required" \
  --field "token:secret:SERVICE_TOKEN:required" \
  --ttl 900 \
  --notify-agent alice
```

Field specs follow `<key>:<text|secret|public_key|select[(opt1|opt2)]>:<label>[:required]`. API JSON requests (`POST /channels/{id}/intakes`) also accept an explicit `fields` array with `options`.

- **Mandatory Cancel**: Every intake card includes both `提交并密封` (`submit`) and `取消` (`cancel`); Cancel cannot be disabled.
- Cancel an intake from the CLI with `workshop channel intake cancel <intake_id> [--channel <channel>]`.
- **Hard TTL**: `ttl_secs` is bounded to `60..=3600` (default `900`) and `on_timeout` is locked to `expire` (no `hold`).
- **Authorized single-use**: Only `target_open_id` may submit or cancel. Invalid `public_key` values (must be single-line `ssh-ed25519`, `ecdsa-sha2-*`, `ssh-rsa`, or `sk-ssh-*`) return an error toast without destroying the card.
- **Terminal overwrite**: `submitted`, `cancelled`, and `expired` (including the 0-token watchdog) patch the card in place, destroying all form inputs. Submitted secret fields display only `[SEALED · sha256:<8hex>…]`.
- **Consume once**: Inspect metadata via `workshop channel intake show <id>` (never returns plaintext secrets), then pass the emitted `interaction_id` to `workshop interact exec <interaction_id> --env SERVICE_TOKEN=$.token -- ...` to burn secrets on first exec.

Example `public_key` value: `ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexampleSyntheticKeyData alice`.

## P-93 delivery controls

Use `--footer-mode auto|card_only|off` on channel configuration. `card_only` is the default. Use `--footer TEXT` for an explicit notation footer, `--raw-text` to force a native text message, and `--preserve-periods` to retain isolated trailing CJK periods. Default outbound text strips isolated trailing `。` while preserving fenced code, inline code, quoted text, and ellipses. Auto mode may upgrade text with metadata to a headless Card v2 with a 60-character summary preview.
