# Human decisions

Use `workshop interact create` for compact decisions. Titles are single-line and limited to 80 Unicode characters. Facts are at most three single-line bullets, 140 characters each, and 320 characters combined.

```sh
workshop interact create --title "<t>" --fact "<context>" --options "opt_a,opt_b"
workshop interact create --title "<t>" --fact "<context>" --schema-file <json>
workshop interact list --status pending
workshop interact show <id>
workshop interact get <id>
workshop interact exec <id> --env KEY=$.path -- <cmd>
workshop interact resolve <id> --payload '{"decision":"approve"}'
workshop interact escalate <id> --note "<why>"
workshop interact cancel <id>
workshop interact create --title "<t>" --material <UUID> --discuss
workshop interact defer <id> --note "<why>"
```

Options have at most four values and each value is at most 40 characters. Secret schemas remain available for write-only collection.

Attach full context with `--material <UUID>` when a card needs more detail. Use `--discuss` when the decision requires a multi-turn conversation in the originating Leader session. Deferring produces `deferred_to_session`, wakes no agents, and returns a jump target.

Apply the Mutual Sanity-Check & Scope Guard to direct human prompts. Scope, repository-root, and bylaws prohibitions remain effective until an intentional override is confirmed. An out-of-scope repository, external messaging domain, or another group's global responsibility stops at step 0 before cross-scope reads or external writes. State the current group and scope concisely and ask whether the message belongs elsewhere. Surface conflicts with verified facts, safety redlines, or target identifiers across every tier.

Fields marked `writeOnly` or `format: "secret"` are collected without echoing. `interact exec` consumes one-time secrets and scrubs output. `interact get` shows `[REDACTED]`. Unanswered cards follow `adopt_default`, `escalate`, `hold`, or `expire`. Use `--route hierarchical` for upstream or human decisions.
