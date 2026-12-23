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

## P-93 delivery controls

Use `--footer-mode auto|card_only|off` on channel configuration. `card_only` is the default. Use `--footer TEXT` for an explicit notation footer, `--raw-text` to force a native text message, and `--preserve-periods` to retain isolated trailing CJK periods. Default outbound text strips isolated trailing `。` while preserving fenced code, inline code, quoted text, and ellipses. Auto mode may upgrade text with metadata to a headless Card v2 with a 60-character summary preview.
