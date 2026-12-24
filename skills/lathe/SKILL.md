---
name: lathe
version: 0.1.0
description: Operate, configure, and troubleshoot the standalone `lathe` Rust agent runner, including its stdio JSONL RPC protocol, multi-dialect SSE wire layer, workspace tools, and LLM-backed context compaction.
---

# lathe

`lathe` is a standalone, single-binary Rust agent runner speaking a newline-delimited JSON RPC protocol over stdio. It supports OpenAI Chat Completions, OpenAI Responses, and Anthropic Messages streaming endpoints with deterministic prompt caching, process-group-isolated shell tools, append-only `.jsonl` sessions, and dual-entry context compaction.

## CLI

- `lathe --version` prints `lathe 0.1.0`.
- `lathe --mode rpc` (or `--rpc`) starts the stdio JSONL RPC loop.
- `--agent-dir DIR` holds `models.json` and optional `primer.md`.
- `--session-dir DIR` stores append-only `<uuid>.jsonl` session files.
- `--session FILE` resumes an existing session from its latest `compaction` checkpoint forward.
- `--provider NAME`, `--model ID`, `--thinking LEVEL`, and `--append-system-prompt FILE|TEXT` configure the active run.

## Guides

- [RPC protocol and lifecycle](references/rpc.md): stdio commands, event frames, environment variables, and usage reporting.
- [Wire dialects and retry](references/dialects.md): `openai-completions`, `openai-responses`, `anthropic-messages`, prefix caching, and fault tolerance.
- [Tools and guardrails](references/tools.md): workspace tools, overflow spill, read-only schema stripping, and HTTP control-plane tools.
- [Context compaction](references/compact.md): `/compact` command interception, RPC `compact`, mid-loop `auto_compact`, and `.jsonl` checkpoints.
