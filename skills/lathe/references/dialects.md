# Wire dialects and retry

`lathe` implements native SSE streaming clients for three wire API dialects with no Node.js runtime dependency.

## Supported dialects

| `models.json` `api` | Endpoint | Usage mapping |
|-|-|-|
| `openai-completions` | `POST .../chat/completions` | `prompt_tokens` -> `input`, `prompt_tokens_details.cached_tokens` or `prompt_cache_hit_tokens` -> `cached`, `completion_tokens` -> `output`. |
| `openai-responses` | `POST .../responses` | `input_tokens` -> `input`, `input_tokens_details.cached_tokens` -> `cached`, `output_tokens` -> `output`. |
| `anthropic-messages` | `POST .../v1/messages` | `input = input_tokens + cache_read_input_tokens + cache_creation_input_tokens`, `cached = cache_read_input_tokens`, `output = output_tokens`. |

Normalization guarantees `cached <= input` and `total >= input + output`. On RPC `turn_end`, `input` reports uncached tokens (`input - cached`) alongside `cacheRead` so downstream aggregators never double-count cache hits.

## Prefix stability and caching

- Tool schemas are sorted deterministically by name.
- Prompt layout is strictly ordered: sorted tool schemas -> static system primer -> append-only conversation history.
- Anthropic requests attach `cache_control: { "type": "ephemeral" }` to the static system primer and the final tool definition.

## Fault tolerance

- `429 Too Many Requests`: honors `Retry-After` (seconds or HTTP-date) with jittered exponential backoff.
- `502` / `503` / `504`, connection resets, and idle SSE stream stalls retry up to the configured bound while emitting `auto_retry_start`.
- `400`, `401`, and `403` fail fast with structured error messages.
- Cancellation immediately aborts in-flight HTTP reads and backoff sleeps.
