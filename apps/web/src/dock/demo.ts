import type {
  Interaction,
  Interactschema,
  Provider,
  Providerprobe,
  Providerprobeinput,
  Quotasnapshot,
} from "@workshop/client";

const stamp = "2026-12-17T10:30:00Z";

export function demoquota(): Quotasnapshot {
  const bucket = (id: string, label: string, window: string, remaining: number, reset: string, detail?: string) => ({
    id,
    label,
    window,
    remaining_pct: remaining,
    used_pct: 100 - remaining,
    reset_at: reset,
    detail: detail ?? null,
  });
  const antigravity = [
    bucket("gemini", "Gemini", "weekly", 7, "2026-12-21T04:00:00Z"),
    bucket("claude", "Claude", "weekly", 98, "2026-12-21T04:00:00Z", "53.6k credits"),
  ];
  const codex = [
    bucket("5h", "5h", "5h", 10, "2026-12-17T14:30:00Z"),
    bucket("7d", "Weekly", "7d", 64, "2026-12-22T09:00:00Z"),
  ];
  return {
    refreshing: false,
    refreshed_at: stamp,
    providers: [
      { id: "antigravity", label: "Antigravity", status: "ok", plan: "Pro", updated_at: stamp, buckets: antigravity },
      { id: "codex", label: "Codex", status: "ok", plan: "Plus", updated_at: stamp, buckets: codex },
    ],
  };
}

export function demoprobe(providers: Provider[], id: string, input: Providerprobeinput = {}): Providerprobe {
  const item = providers.find((row) => row.id === id);
  if (!item) {
    return {
      ok: false,
      provider: id,
      provider_id: id,
      harness: "pi",
      wire_api: input.wire_api ?? "responses",
      endpoint: "",
      model: input.model ?? null,
      http_status: 404,
      latency_ms: 12,
      response_preview: null,
      error: "Provider not found",
    };
  }
  const wire = input.wire_api ?? item.wire_api;
  const base = item.base_url.replace(/\/+$/, "");
  const endpoint = input.model ? base + (wire === "anthropic" ? "/messages" : "/responses") : base + "/models";
  return {
    ok: true,
    provider: item.name,
    provider_id: item.id,
    harness: item.harness,
    wire_api: wire,
    endpoint,
    model: input.model ?? null,
    http_status: 200,
    latency_ms: 142,
    response_preview: "OK",
    error: null,
  };
}

const provider: Interactschema["properties"] = {
  provider: {
    type: "string",
    title: "Provider",
    default: "anthropic",
    oneOf: [
      { const: "anthropic", title: "Anthropic", description: "Claude models" },
      { const: "openai", title: "OpenAI", description: "GPT models" },
    ],
  },
  api_key: { type: "string", title: "API key", format: "secret", writeOnly: true },
};
const boot = Date.now();

export function demointeractions(): Interaction[] {
  const stamp = new Date(boot).toISOString();
  return [
    {
      id: "int-demo-provider",
      source_group_id: "demo",
      source_agent_id: "ada",
      task_id: null,
      target: "hanyuanxi#human",
      holder_group_id: null,
      route: "escalate",
      priority: "high",
      title: "Onboard a model provider",
      facts: ["Codex quota is at 10% for the 5h window", "A fallback provider keeps builds moving"],
      schema: {
        type: "object",
        required: ["provider", "api_key"],
        default: { provider: "anthropic" },
        properties: provider,
      },
      ttl_secs: 600,
      expires_at: new Date(boot + 582000).toISOString(),
      on_timeout: "escalate",
      status: "pending",
      created_at: stamp,
      updated_at: stamp,
    },
  ];
}
