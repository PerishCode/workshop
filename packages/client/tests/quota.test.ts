import { afterEach, expect, it, vi } from "vitest";
import {
  ApiError,
  WorkshopClient,
  type Channelcircuit,
  type Channeloverview,
  type Channelrule,
  type Providerprobe,
  type Providerprobeinput,
} from "@/index";

afterEach(() => vi.unstubAllGlobals());

function stub(body: unknown) {
  const fetcher = vi.fn().mockImplementation(async () => Response.json(body));
  vi.stubGlobal("fetch", fetcher);
  return fetcher;
}

it("reads and refreshes the subscription quota snapshot", async () => {
  const quota = { providers: [], refreshing: false };
  const fetcher = stub({ quota });
  const api = new WorkshopClient();
  expect((await api.getQuota()).quota).toEqual(quota);
  expect((await api.refreshQuota()).quota).toEqual(quota);
  expect(fetcher.mock.calls[0][0]).toBe("/api/v1/quota");
  expect(fetcher.mock.calls[1][0]).toBe("/api/v1/quota/refresh");
  expect(fetcher.mock.calls[1][1].method).toBe("POST");
});

it("appends the dashboard window only when it narrows the range", async () => {
  const fetcher = stub({ dashboard: {} });
  const api = new WorkshopClient();
  await api.getDashboard();
  await api.getDashboard("g1", "all");
  await api.getDashboard("g1", "7d");
  await api.getDashboard(undefined, "24h");
  expect(fetcher.mock.calls.map((call) => call[0])).toEqual([
    "/api/v1/dashboard",
    "/api/v1/dashboard?group_id=g1",
    "/api/v1/dashboard?group_id=g1&window=7d",
    "/api/v1/dashboard?window=24h",
  ]);
});

it("posts fine-grained task progress", async () => {
  const fetcher = stub({ task: { id: "t1" } });
  const api = new WorkshopClient();
  const body = { phase: "working" as const, progress: 40, status_note: "Compiling" };
  expect((await api.progressTask("g1", "t1", body)).task.id).toBe("t1");
  expect(fetcher.mock.calls[0][0]).toBe("/api/v1/groups/g1/tasks/t1/progress");
  expect(fetcher.mock.calls[0][1].method).toBe("POST");
  expect(JSON.parse(fetcher.mock.calls[0][1].body)).toEqual(body);
});

it("probes an external provider endpoint with optional input", async () => {
  const probe: Providerprobe = {
    ok: true,
    provider: "deepseek",
    provider_id: "prv-1",
    harness: "pi",
    wire_api: "responses",
    endpoint: "https://api.teamorouter.ai/v1/responses",
    model: "deepseek-flash",
    http_status: 200,
    latency_ms: 820,
    response_preview: "OK",
    error: null,
  };
  const fetcher = stub(probe);
  const api = new WorkshopClient();
  const input: Providerprobeinput = { model: "deepseek-flash", wire_api: "responses", timeout_secs: 10 };
  expect(await api.testProvider("prv-1")).toEqual(probe);
  expect(await api.testProvider("prv-1", input)).toEqual(probe);
  expect(fetcher.mock.calls[0][0]).toBe("/api/v1/providers/prv-1/test");
  expect(fetcher.mock.calls[0][1].method).toBe("POST");
  expect(JSON.parse(fetcher.mock.calls[0][1].body)).toEqual({});
  expect(JSON.parse(fetcher.mock.calls[1][1].body)).toEqual(input);
});

it("fetches channel overview, circuit controls, rules, and pause/resume endpoints", async () => {
  const funnel = {
    ingress_total: 100,
    handled_zero_token: 60,
    breaker_blocked: 5,
    quota_shed: 3,
    quarantined: 2,
    alert_folded: 10,
    woke_turns: 20,
  };
  const overview: Channeloverview = {
    window: "24h",
    summary: {
      total_channels: 1,
      connected_channels: 1,
      degraded_channels: 0,
      paused_channels: 0,
      ...funnel,
      deliveries_applied: 18,
      deliveries_pending: 1,
      deliveries_failed: 0,
      deliveries_unknown: 1,
      attributed_tokens: 42000,
    },
    channels: [
      {
        id: "ch-1",
        name: "Feishu Ops",
        kind: "feishu",
        status: "connected",
        connected: true,
        last_error: null,
        circuit_mode: "auto",
        quota_floor_pct: 25,
        funnel,
        deliveries: { applied: 18, pending: 1, failed: 0, unknown: 1 },
        attribution: { turns: 20, input_tokens: 30000, output_tokens: 12000, total_tokens: 42000 },
      },
    ],
  };
  const circuit: Channelcircuit = {
    config: {
      channel_id: "ch-1",
      mode: "open",
      per_sender_limit: 5,
      per_sender_window_secs: 600,
      per_chat_limit: 12,
      per_chat_window_secs: 600,
      per_channel_limit: 30,
      per_channel_window_secs: 600,
      global_limit: 60,
      global_window_secs: 600,
      cooldown_secs: 300,
      quota_floor_pct: 30,
      updated_at: "2026-12-21T00:00:00Z",
    },
    status: {
      channel_id: "ch-1",
      mode: "open",
      state: "open",
      handled_0token_today: 60,
      blocked_today: 5,
      wakes_today: 20,
      quota_min_pct: 48,
    },
  };
  const rule: Channelrule = {
    id: "r-1",
    channel_id: "ch-1",
    priority: 10,
    enabled: true,
    prefix: "/ping",
    action: { type: "static_reply", text: "pong" },
    cooldown_secs: 0,
    created_at: "2026-12-21T00:00:00Z",
    updated_at: "2026-12-21T00:00:00Z",
  };
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json(overview))
    .mockResolvedValueOnce(Response.json(overview))
    .mockResolvedValueOnce(Response.json(circuit))
    .mockResolvedValueOnce(Response.json(circuit))
    .mockResolvedValueOnce(Response.json({ rules: [rule] }))
    .mockResolvedValueOnce(Response.json({ channel: { id: "ch-1", status: "paused" } }))
    .mockResolvedValueOnce(Response.json({ channel: { id: "ch-1", status: "connecting" } }))
    .mockResolvedValueOnce(new Response(JSON.stringify({ error: "not found" }), { status: 404 }));
  vi.stubGlobal("fetch", fetcher);

  const api = new WorkshopClient();
  expect(await api.channelOverview()).toEqual(overview);
  expect(await api.channelOverview("7d")).toEqual(overview);
  expect(await api.channelCircuit("ch-1")).toEqual(circuit);
  expect(await api.updateChannelCircuit("ch-1", { mode: "open", quota_floor_pct: 30 })).toEqual(circuit);
  expect((await api.channelRules("ch-1")).rules).toEqual([rule]);
  expect((await api.pauseChannel("ch-1")).channel.status).toBe("paused");
  expect((await api.resumeChannel("ch-1")).channel.status).toBe("connecting");
  await expect(api.channelOverview("24h")).rejects.toMatchObject({ status: 404 });
  expect(new ApiError(404, null, "not found").status).toBe(404);

  expect(fetcher.mock.calls.map((call) => [call[0], call[1].method])).toEqual([
    ["/api/v1/channels/overview", "GET"],
    ["/api/v1/channels/overview?window=7d", "GET"],
    ["/api/v1/channels/ch-1/circuit", "GET"],
    ["/api/v1/channels/ch-1/circuit", "PATCH"],
    ["/api/v1/channels/ch-1/rules", "GET"],
    ["/api/v1/channels/ch-1/pause", "POST"],
    ["/api/v1/channels/ch-1/resume", "POST"],
    ["/api/v1/channels/overview?window=24h", "GET"],
  ]);
  expect(JSON.parse(fetcher.mock.calls[3][1].body)).toEqual({ mode: "open", quota_floor_pct: 30 });
});
