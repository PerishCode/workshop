import { afterEach, expect, it, vi } from "vitest";
import {
  EventStream,
  WorkshopClient,
  applybatch,
  applyEvent,
  empty,
  emptywindow,
  mergeposts,
  mergeturns,
  diagnostics,
  type Envelope,
  type Post,
  type Snapshot,
  type Turn,
} from "@/index";

afterEach(() => {
  vi.unstubAllGlobals();
});

const base = "https://workshop.perish";
const at = "2026-12-18T04:00:00Z";

function maketurn(id: string, output: string, started = at): Turn {
  return {
    id,
    group_id: "g1",
    agent_id: "a1",
    lease_id: "l1",
    template_id: null,
    harness: "codex",
    model: "gpt",
    state: "completed",
    prompt: "p",
    output,
    tools: [],
    usage: { input: 1, output: 1, cached: 0, total: 2 },
    started_at: started,
    ended_at: started,
    error: null,
  };
}

function makepost(id: string, seq: number): Post {
  return {
    id,
    seq,
    group_id: "g1",
    author_agent_id: null,
    author_label: "Operator",
    body: "post-" + seq,
    mentions: [],
    woke_agent_ids: [],
    material_ids: [],
    created_at: at,
  };
}

it("serializes group slimming and bidirectional turn/post page endpoints", async () => {
  const fetcher = vi.fn(async () => Response.json({ ok: true }));
  vi.stubGlobal("fetch", fetcher);
  const client = new WorkshopClient(base);
  await client.getGroup("g1", { turnsLimit: 0, postsLimit: 0 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1?turns_limit=0&posts_limit=0",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getTurns("g1", { agent_id: "a1", before: 50, limit: 30 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/turns?agent_id=a1&before=50&limit=30",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getTurns("g1", { agentId: "a1", after: 10, limit: 20 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/turns?agent_id=a1&after=10&limit=20",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getTurn("g1", "t1");
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/turns/t1",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getPosts("g1", { before: 40, limit: 50 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/posts?before=40&limit=50",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getPosts("g1", { after: 40, limit: 25 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/posts?after=40&limit=25",
    expect.objectContaining({ method: "GET" }),
  );
});

it("merges turn and post pages without duplicates or clobbering richer turn data", () => {
  const rich = {
    ...maketurn("t2", "long streaming output", "2026-12-18T04:01:00Z"),
    tools: [{ tool: "read", detail: "a.rs" }],
  };
  const older = maketurn("t1", "older", "2026-12-18T04:00:00Z");
  const slim = maketurn("t2", "short", "2026-12-18T04:01:00Z");
  const newer = maketurn("t3", "newer", "2026-12-18T04:02:00Z");
  const prepended = mergeturns([rich], [older, slim], true);
  expect(prepended.map((row) => row.id)).toEqual(["t1", "t2"]);
  expect(prepended[1].output).toBe("long streaming output");
  expect(prepended[1].tools).toHaveLength(1);
  const appended = mergeturns(prepended, [newer, slim], false);
  expect(appended.map((row) => row.id)).toEqual(["t1", "t2", "t3"]);

  const posts = mergeposts([makepost("p2", 2)], [makepost("p1", 1), makepost("p2", 2), makepost("p3", 3)]);
  expect(posts.map((row) => row.seq)).toEqual([1, 2, 3]);

  let snap: Snapshot = {
    ...empty(),
    postwindows: {
      g1: { ...emptywindow(), oldest: 1, newest: 2, loaded: true },
    },
  };
  snap = applyEvent(snap, { seq: 1, group_id: "g1", at, payload: { type: "post_created", data: makepost("p3", 3) } });
  expect(snap.postwindows.g1.newest).toBe(3);
  expect(snap.postwindows.g1.hasnewer).toBe(false);
  snap = applyEvent(snap, { seq: 2, group_id: "g1", at, payload: { type: "post_created", data: makepost("p5", 5) } });
  expect(snap.postwindows.g1.hasnewer).toBe(true);
});

it("posts client diagnostics matching the shared wire contract and surfaces errors", async () => {
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json({ accepted: 1, total_stored: 5, path: "/tmp/client-freeze.jsonl" }))
    .mockResolvedValueOnce(Response.json({ error: { message: "bad kind" } }, { status: 400 }));
  vi.stubGlobal("fetch", fetcher);
  const batch = {
    session_id: "sess-1",
    client_version: "0.1.0",
    boot_id: "boot-1",
    web_version: "web-1",
    route: "#/groups/g1",
    events: [{ at, kind: "freeze" as const, duration_ms: 2400, detail: "worker_stall" }],
  };
  const receipt = await diagnostics(base + "/", batch, { token: "tok", keepalive: true, timeout: 3000 });
  expect(receipt).toEqual({ accepted: 1, total_stored: 5, path: "/tmp/client-freeze.jsonl" });
  const [url, init] = fetcher.mock.calls[0];
  expect(url).toBe(base + "/api/v1/diagnostics/client");
  expect(init.method).toBe("POST");
  expect(init.credentials).toBe("include");
  expect(init.keepalive).toBe(true);
  expect(JSON.parse(init.body)).toEqual(batch);
  await expect(diagnostics(base, batch)).rejects.toThrow("bad kind");
});

it("deduplicates onerror/onclose retries, applies jitter, resets cursor, and detects bursts", () => {
  vi.useFakeTimers();
  const sockets: Socket[] = [];
  class Socket {
    onopen = () => {};
    onmessage = (frame: { data: string }) => void frame;
    onerror = () => {};
    onclose = () => {};
    close = vi.fn();
    constructor(readonly url: URL) {
      sockets.push(this);
    }
  }
  vi.stubGlobal("WebSocket", Socket);
  const hooks = {
    ondisconnect: vi.fn(),
    onreconnect: vi.fn(),
    onerror: vi.fn(),
    onburst: vi.fn(),
  };
  const stream = new EventStream(base, 10, "ws", vi.fn(), {
    jitter: () => 1,
    burstlimit: 3,
    burstwindow: 1000,
    hooks,
  });
  const got: number[] = [];
  const off = stream.subscribe((event) => got.push(event.seq));
  expect(sockets).toHaveLength(1);
  sockets[0].onopen();
  expect(hooks.onreconnect).not.toHaveBeenCalled();
  for (const seq of [11, 12, 13]) {
    sockets[0].onmessage({
      data: JSON.stringify({ seq, payload: { type: "post_created", data: makepost("p" + seq, seq) } }),
    });
  }
  expect(got).toEqual([11, 12, 13]);
  expect(hooks.onburst).toHaveBeenCalledTimes(1);
  const [burstcount, burstwin, burstbytes, burstparse] = hooks.onburst.mock.calls[0];
  expect(burstcount).toBe(3);
  expect(burstwin).toBeGreaterThanOrEqual(1);
  expect(burstbytes).toBeGreaterThan(0);
  expect(burstparse).toBeGreaterThanOrEqual(0);
  sockets[0].onerror();
  sockets[0].onclose();
  expect(hooks.onerror).toHaveBeenCalledTimes(1);
  expect(hooks.ondisconnect).toHaveBeenCalledWith(1, 650);
  vi.advanceTimersByTime(649);
  expect(sockets).toHaveLength(1);
  vi.advanceTimersByTime(1);
  expect(sockets).toHaveLength(2);
  expect(sockets[1].url.searchParams.get("since_seq")).toBe("13");
  sockets[1].onopen();
  expect(hooks.onreconnect).toHaveBeenCalledTimes(1);
  stream.reset(2, true);
  expect(sockets).toHaveLength(3);
  expect(sockets[2].url.searchParams.get("since_seq")).toBe("2");
  off();
  vi.runAllTimers();
  expect(sockets).toHaveLength(3);
  vi.useRealTimers();
});

it("keeps history and posts sorted on fast-path updates and out-of-order inserts", () => {
  let snap = empty();
  const t1 = maketurn("t1", "a", "2026-12-18T04:01:00Z");
  const t2 = { ...maketurn("t2", "b", "2026-12-18T04:02:00Z"), lease_id: "l2" };
  const t0 = { ...maketurn("t0", "c", "2026-12-18T04:00:00Z"), lease_id: "l0" };
  snap = applyEvent(snap, { seq: 1, group_id: "g1", at, payload: { type: "turn_changed", data: t1 } });
  snap = applyEvent(snap, { seq: 2, group_id: "g1", at, payload: { type: "turn_changed", data: t2 } });
  const before = snap.history;
  snap = applyEvent(snap, {
    seq: 3,
    group_id: "g1",
    at,
    payload: { type: "turn_delta", data: { lease_id: "l2", delta: "!" } },
  });
  expect(snap.history).not.toBe(before);
  expect(snap.history.map((item) => item.id)).toEqual(["t1", "t2"]);
  expect(snap.history[1].output).toBe("b!");
  snap = applyEvent(snap, { seq: 4, group_id: "g1", at, payload: { type: "turn_changed", data: t0 } });
  expect(snap.history.map((item) => item.id)).toEqual(["t0", "t1", "t2"]);
  snap = applyEvent(snap, { seq: 5, group_id: "g1", at, payload: { type: "post_created", data: makepost("p2", 2) } });
  snap = applyEvent(snap, { seq: 6, group_id: "g1", at, payload: { type: "post_created", data: makepost("p3", 3) } });
  snap = applyEvent(snap, { seq: 7, group_id: "g1", at, payload: { type: "post_created", data: makepost("p1", 1) } });
  expect(snap.posts.map((item) => item.seq)).toEqual([1, 2, 3]);
});

it("batches streaming deltas, tools, and usage with single copy-on-write and preserves burst telemetry", () => {
  const t1 = maketurn("t1", "hi", "2026-12-18T04:01:00Z");
  const t2 = { ...maketurn("t2", "yo", "2026-12-18T04:02:00Z"), lease_id: "l2" };
  let base = empty();
  base = applyEvent(base, { seq: 1, group_id: "g1", at, payload: { type: "turn_changed", data: t2 } });
  base = applyEvent(base, { seq: 2, group_id: "g1", at, payload: { type: "turn_changed", data: t1 } });
  const origout = base.output;
  const origtools = base.tools;
  const origusage = base.usage;
  const orighist = base.history;
  const events: Envelope[] = [];
  let seq = 3;
  for (let i = 0; i < 100; i += 1) {
    events.push({
      seq: seq++,
      group_id: "g1",
      at,
      payload: { type: "turn_delta", data: { lease_id: "l2", delta: "x" } },
    });
  }
  for (let i = 0; i < 70; i += 1) {
    events.push({
      seq: seq++,
      group_id: "g1",
      at,
      payload: { type: "tool_activity", data: { lease_id: "l2", tool: "read", detail: "f" + i } },
    });
  }
  for (let i = 0; i < 21; i += 1) {
    events.push({
      seq: seq++,
      group_id: "g1",
      at,
      payload: {
        type: "usage_updated",
        data: { agent_id: "a1", lease_id: "l2", usage: { input: i, output: 1, cached: 0, total: i + 1 } },
      },
    });
  }
  const next = applybatch(base, events);
  expect(next.seq).toBe(193);
  expect(next.output).not.toBe(origout);
  expect(next.tools).not.toBe(origtools);
  expect(next.usage).not.toBe(origusage);
  expect(next.history).not.toBe(orighist);
  expect(base.output.l2).toBe("yo");
  expect(base.tools.l2).toHaveLength(0);
  expect(next.output.l2).toBe("yo" + "x".repeat(100));
  expect(next.turns.l2.output).toBe("yo" + "x".repeat(100));
  expect(next.tools.l2).toHaveLength(64);
  expect(next.tools.l2[0].detail).toBe("f6");
  expect(next.tools.l2[63].detail).toBe("f69");
  expect(next.usage.a1).toEqual({ input: 20, output: 1, cached: 0, total: 21 });
  expect(next.turns.l2.usage).toEqual({ input: 20, output: 1, cached: 0, total: 21 });
  expect(next.history.map((row) => row.id)).toEqual(["t1", "t2"]);
  const stale = applybatch(next, events);
  expect(stale).toBe(next);

  const mixed = applybatch(next, [
    {
      seq: 194,
      group_id: "g1",
      at,
      payload: { type: "turn_delta", data: { lease_id: "l1", delta: "!" } },
    },
    {
      seq: 195,
      group_id: "g1",
      at,
      payload: { type: "post_created", data: makepost("p1", 1) },
    },
    {
      seq: 196,
      group_id: "g1",
      at,
      payload: { type: "turn_delta", data: { lease_id: "l1", delta: "?" } },
    },
  ]);
  expect(mixed.output.l1).toBe("hi!?");
  expect(mixed.posts.map((row) => row.seq)).toEqual([1]);
});

it("flushes peak sse burst counts and byte totals on rollover and close", () => {
  const sockets: Socket[] = [];
  class Socket {
    onopen = () => {};
    onmessage = (frame: { data: string }) => void frame;
    onerror = () => {};
    onclose = () => {};
    close = vi.fn();
    constructor(readonly url: URL) {
      sockets.push(this);
    }
  }
  vi.stubGlobal("WebSocket", Socket);
  const onburst = vi.fn();
  const stream = new EventStream(base, 0, "ws", vi.fn(), {
    burstlimit: 40,
    burstwindow: 1000,
    hooks: { onburst },
  });
  const off = stream.subscribe(() => {});
  let expectedbytes = 0;
  for (let seq = 1; seq <= 191; seq += 1) {
    const raw = JSON.stringify({ seq, payload: { type: "turn_delta", data: { lease_id: "l1", delta: "a" } } });
    expectedbytes += raw.length;
    sockets[0].onmessage({ data: raw });
  }
  off();
  const calls = onburst.mock.calls;
  expect(calls.length).toBeGreaterThanOrEqual(4);
  const last = calls[calls.length - 1];
  expect(last[0]).toBe(191);
  expect(last[2]).toBe(expectedbytes);
  expect(last[3]).toBeGreaterThanOrEqual(0);
});

function channelreply(url: string, method: string): Response {
  const reply = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
  if (url.includes("/threads/chat%20alpha")) {
    const items = [
      {
        id: "in1",
        kind: "inbound",
        created_at: at,
        rendered_text: "hello",
        raw_payload_json: '{"text":"hello"}',
        live_status: { closed: false, stage: "running", label: "Checking", eta: "10s", updated_at: at },
        risk_flags: ["red:oversight_suppression"],
        external_id: "msg1",
        dispatch_group_id: "g1",
      },
      { id: "out1", kind: "outbound", source: "delivery", created_at: at, rendered_text: "done", external_id: "e1" },
      {
        id: "sec1",
        kind: "security",
        created_at: at,
        severity: "red",
        event_kind: "cage_block",
        code: "secret_pattern",
        summary: "Blocked token",
        source_ref: "rule:secret",
      },
    ];
    const security = [
      {
        id: "sec1",
        channel_id: "ch1",
        severity: "red",
        kind: "cage_block",
        summary: "Blocked token",
        detail_json: '{"rule":"uri_secret"}',
        created_at: at,
      },
    ];
    const dispatches = [{ id: "d1", target_group_id: "g1", source_ingress_id: "in1" }];
    return reply({
      channel_id: "ch1",
      chat_id: "chat alpha",
      thread_id: "th1",
      items,
      security_events: security,
      dispatches,
      next_cursor: "cur2",
      prev_cursor: "cur0",
      has_more: true,
    });
  }
  if (url.includes("/threads")) {
    const row = {
      chat_id: "chat alpha",
      chat_name: "Ops Room",
      sender_name: "Sender A",
      muted: true,
      live_status: { closed: false, stage: "running", label: "Checking", eta: "10s", updated_at: at },
      quarantined: false,
      security_event_count: 1,
      max_risk_severity: "red",
    };
    return reply({ channel_id: "ch1", threads: [row], next_cursor: "tcur2", prev_cursor: null, has_more: true });
  }
  if (url.endsWith("/rules") && method === "POST") {
    const rule = {
      id: "r1",
      channel_id: "ch1",
      priority: 5,
      enabled: true,
      chat_id: "chat alpha",
      action: { type: "drop_silent" },
      cooldown_secs: 0,
      created_at: at,
      updated_at: at,
    };
    return reply({ rule }, 201);
  }
  if (url.endsWith("/rules/r1") && method === "DELETE") return reply({ deleted: true, rule_id: "r1" });
  if (url.endsWith("/pause") || url.endsWith("/resume") || url.endsWith("/channels/ch1")) {
    const paused = url.endsWith("/pause");
    const channel = {
      id: "ch1",
      name: "Bot",
      kind: "feishu",
      mode: paused ? "paused" : "ingress_and_delivery",
      status: paused ? "paused" : "connected",
      delivery_policy: "secretary_only",
      has_credentials: true,
      created_at: at,
      updated_at: at,
    };
    return reply({ channel });
  }
  return reply({});
}

it("fetches channel threads and timeline with bidirectional cursor pagination", async () => {
  const calls: Array<{ url: string; method: string }> = [];
  const fetcher = vi.fn(async (input: string | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    calls.push({ url, method });
    return channelreply(url, method);
  });
  vi.stubGlobal("fetch", fetcher);
  const api = new WorkshopClient(base);
  const list = await api.listChannelThreads("ch1", { chat_id: "chat alpha", limit: 25, cursor: "tcur1" });
  expect(list.channel_id).toBe("ch1");
  expect(list.next_cursor).toBe("tcur2");
  expect(list.prev_cursor).toBeNull();
  expect(list.has_more).toBe(true);
  expect(list.threads[0].chat_name).toBe("Ops Room");
  expect(list.threads[0].muted).toBe(true);
  expect(list.threads[0].live_status?.label).toBe("Checking");
  const page = await api.getChannelThread("ch1", "chat alpha", {
    thread_id: "th1",
    limit: 50,
    before: "older cursor",
    after: "newer cursor",
  });
  expect(page.items).toHaveLength(3);
  expect(page.items[1].source).toBe("delivery");
  expect(page.items[2].event_kind).toBe("cage_block");
  expect(page.items[0].live_status?.stage).toBe("running");
  expect(page.security_events[0].detail_json).toBe('{"rule":"uri_secret"}');
  expect(page.security_events).toHaveLength(1);
  expect(page.dispatches?.[0].target_group_id).toBe("g1");
  expect(page.next_cursor).toBe("cur2");
  expect(page.prev_cursor).toBe("cur0");
  const rule = await api.createChannelRule("ch1", {
    priority: 5,
    chat_id: "chat alpha",
    action: { type: "drop_silent" },
  });
  expect(rule.rule.id).toBe("r1");
  expect((await api.deleteChannelRule("ch1", "r1")).deleted).toBe(true);
  expect((await api.pauseChannel("ch1")).channel.status).toBe("paused");
  expect((await api.resumeChannel("ch1")).channel.status).toBe("connected");
  expect((await api.updateChannel("ch1", { delivery_policy: "disabled" })).channel.id).toBe("ch1");
  expect(calls[0].url).toContain("chat_id=chat%20alpha&limit=25&cursor=tcur1");
  expect(calls[1].url).toContain("include_ephemeral=false");
  expect(calls[1].url).toContain("thread_id=th1&limit=50&before=older%20cursor&after=newer%20cursor");
});
