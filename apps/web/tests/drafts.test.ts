import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { Flusher, Heartbeat, Ring, attachprobes, classify } from "@/recorder";
import { expect, it, vi } from "vitest";
import { WorkshopClient, applyEvent, empty, type Diagreceipt } from "@workshop/client";
import App, { openpath } from "@/App.svelte";
import Header from "@/lib/components/Header.svelte";
import Upgrade from "@/lib/components/Upgrade.svelte";
import { emptydrafts, groupdraft, loaddrafts, savedrafts } from "@/lib/drafts";
import { demodashboard, demodaemon, demoharnesses, fixture } from "@/lib/fixture";
import { load } from "@/lib/load";
import { Store, view } from "@/lib/store";
import Telemetry from "@/dashboard/Telemetry.svelte";
import { quotalegend } from "@/dashboard/quota";
import Agentchat, { guard } from "@/views/Agentchat.svelte";
import Groupchat from "@/views/Groupchat.svelte";
import {
  STORAGE_KEY,
  applytheme,
  detectlight,
  nexttheme,
  parsetheme,
  readtheme,
  resolvetone,
  themeicon,
  themelabel,
  watchlight,
} from "@/window/theme";

it("persists group and agent drafts across reloads and view renders", () => {
  const bag = new Map<string, string>();
  const storage = {
    getItem: (key: string) => bag.get(key) ?? null,
    setItem: (key: string, value: string) => {
      bag.set(key, value);
    },
  };
  vi.stubGlobal("sessionStorage", storage);
  try {
    const drafts = emptydrafts();
    drafts.group.g1 = { body: "Draft group post", link: "brief2", wake: false };
    drafts.agent.ada = "Draft agent prompt";
    savedrafts(drafts);

    const restored = loaddrafts();
    expect(groupdraft(restored, "g1")).toEqual({ body: "Draft group post", link: "brief2", wake: false });
    expect(groupdraft(restored, "missing")).toEqual({ body: "", link: "", wake: true });
    expect(restored.agent.ada).toBe("Draft agent prompt");

    const store = new Store();
    const detail = view(store.data, store.data.groups[0]);
    restored.group[detail.group.id] = { body: "Keep group text", link: "", wake: true };
    restored.agent[detail.agents[0].id] = "Keep agent text";

    const grouphtml = render(Groupchat, {
      props: {
        store,
        detail,
        drafts: restored,
        inspect: () => {},
        add: () => {},
      },
    }).body;
    expect(grouphtml).toContain("Keep group text");

    const agenthtml = render(Agentchat, {
      props: {
        store,
        detail,
        data: store.data,
        drafts: restored,
        agent: detail.agents[0],
        inspect: () => {},
        back: () => {},
      },
    }).body;
    expect(agenthtml).toContain("Keep agent text");
  } finally {
    vi.unstubAllGlobals();
  }
});

it("silences prompt success toast while still surfacing send errors", async () => {
  const notices: { text: string; error?: boolean }[] = [];
  const store = new Store(
    undefined,
    undefined,
    () => {},
    (text, error) => notices.push({ text, error }),
  );
  const agent = store.data.agents[0];
  await store.prompt(agent, "Hello", false);
  await store.prompt(agent, "Steer", true);
  expect(notices).toEqual([]);

  const failing = new Store(
    undefined,
    {
      promptAgent: vi.fn().mockRejectedValue(new Error("network down")),
    } as never,
    () => {},
    (text, error) => notices.push({ text, error }),
  );
  const ok = await failing.prompt(agent, "Retry", false);
  expect(ok).toBe(false);
  expect(notices).toEqual([{ text: "network down", error: true }]);
});

it("tracks per-agent inflight guards across switches, duplicates, and errors", async () => {
  const store = new Store();
  const detail = view(store.data, store.data.groups[0]);
  const agent = detail.agents[0];
  const empty = render(Agentchat, {
    props: {
      store,
      detail,
      data: store.data,
      drafts: emptydrafts(),
      agent,
      inspect: () => {},
      back: () => {},
    },
  }).body;
  expect(empty).toMatch(/disabled[^>]*>[\s\S]*?(?:Steer|Send)/);

  const drafts = emptydrafts();
  drafts.agent[agent.id] = "Ready";
  const ready = render(Agentchat, {
    props: {
      store,
      detail,
      data: store.data,
      drafts,
      agent,
      inspect: () => {},
      back: () => {},
    },
  }).body;
  expect(ready).toContain("Interrupt");
  expect(ready).toContain("Steer");

  let state: Record<string, boolean> = {};
  const read = () => state;
  const write = (next: Record<string, boolean>) => {
    state = next;
  };
  const defer = () => {
    let resolve!: (value: boolean) => void;
    let reject!: (reason: Error) => void;
    const promise = new Promise<boolean>((ok, fail) => {
      resolve = ok;
      reject = fail;
    });
    return { promise, resolve, reject };
  };
  const pendinga = defer();
  const pendingb = defer();
  const taska = vi.fn(() => pendinga.promise);
  const taskb = vi.fn(() => pendingb.promise);

  const first = guard("a", read, write, taska, false);
  expect(state).toEqual({ a: true });

  const dup = await guard("a", read, write, taska, false);
  expect(dup).toBe(false);
  expect(taska).toHaveBeenCalledTimes(1);

  const second = guard("b", read, write, taskb, false);
  expect(state).toEqual({ a: true, b: true });

  pendinga.resolve(true);
  expect(await first).toBe(true);
  expect(state).toEqual({ b: true });

  const retry = guard("a", read, write, async () => true, false);
  expect(state).toEqual({ b: true, a: true });
  expect(await retry).toBe(true);
  expect(state).toEqual({ b: true });

  pendingb.reject(new Error("boom"));
  await expect(second).rejects.toThrow("boom");
  expect(state).toEqual({});

  const after = await guard("b", read, write, async () => true, false);
  expect(after).toBe(true);
  expect(state).toEqual({});
});

it("surfaces degraded runtime host status in Upgrade banner", () => {
  const html = render(Upgrade, {
    props: {
      daemon: { ...demodaemon(), status: "degraded" },
      upgrade: () => {},
    },
  }).body;
  expect(html).toContain("Degraded");
  expect(html).toContain("Runtime host connection is degraded");
});

it("parses, reads, resolves, cycles and applies theme with 0-FOUC localStorage mirror", () => {
  const bag = new Map<string, string>();
  const storage = {
    getItem: (key: string) => bag.get(key) ?? null,
    setItem: (key: string, value: string) => {
      bag.set(key, value);
    },
  };
  let content = "#12100e";
  const dataset: Record<string, string> = {};
  const style: Record<string, string> = {};
  const meta = {
    setAttribute: (name: string, value: string) => {
      if (name === "content") content = value;
    },
  };
  let light = false;
  let listener: ((event: MediaQueryListEvent) => void) | undefined;
  const media = {
    get matches() {
      return light;
    },
    addEventListener: (kind: string, fn: (event: MediaQueryListEvent) => void) => {
      if (kind === "change") listener = fn;
    },
    removeEventListener: (kind: string, fn: (event: MediaQueryListEvent) => void) => {
      if (kind === "change" && listener === fn) listener = undefined;
    },
  };
  vi.stubGlobal("localStorage", storage);
  vi.stubGlobal("matchMedia", () => media);
  vi.stubGlobal("document", {
    documentElement: { dataset, style },
    querySelector: (selector: string) => (selector === 'meta[name="theme-color"]' ? meta : null),
  });
  try {
    expect(STORAGE_KEY).toBe("workshop.theme");
    expect(parsetheme("system")).toBe("system");
    expect(parsetheme("light")).toBe("light");
    expect(parsetheme("dark")).toBe("dark");
    expect(parsetheme("neon")).toBe("dark");
    expect(parsetheme(null)).toBe("dark");
    expect(readtheme()).toBe("dark");
    expect(detectlight()).toBe(false);

    expect(nexttheme("dark")).toBe("light");
    expect(nexttheme("light")).toBe("system");
    expect(nexttheme("system")).toBe("dark");
    expect([themelabel("dark"), themelabel("light"), themelabel("system")]).toEqual(["Dark", "Light", "System"]);
    expect([themeicon("dark"), themeicon("light"), themeicon("system")]).toEqual(["moon", "sun", "system"]);

    expect(resolvetone("dark", true)).toBe("dark");
    expect(resolvetone("light", false)).toBe("light");
    expect(resolvetone("system", true)).toBe("light");
    expect(resolvetone("system", false)).toBe("dark");

    expect(applytheme("light", false)).toBe("light");
    expect(bag.get(STORAGE_KEY)).toBe("light");
    expect(dataset.theme).toBe("light");
    expect(dataset.tone).toBe("light");
    expect(content).toBe("#f5f2eb");
    expect(readtheme()).toBe("light");

    expect(applytheme("system", false)).toBe("dark");
    expect(bag.get(STORAGE_KEY)).toBe("system");
    expect(dataset.theme).toBe("dark");
    expect(content).toBe("#12100e");

    const seen: boolean[] = [];
    const stop = watchlight((value) => seen.push(value));
    expect(seen).toEqual([false]);
    light = true;
    listener?.({ matches: true } as MediaQueryListEvent);
    expect(seen).toEqual([false, true]);
    expect(resolvetone("system")).toBe("light");
    expect(applytheme("system")).toBe("light");
    expect(content).toBe("#f5f2eb");
    stop();
    expect(listener).toBeUndefined();

    const app = render(App).body;
    expect(app).toContain('data-tone="light"');

    const headlight = render(Header, {
      props: { status: "Live", busy: false, theme: "light", tone: "light", navigate: () => {}, refresh: () => {} },
    }).body;
    expect(headlight).toContain("System");
    const headsys = render(Header, {
      props: { status: "Live", busy: false, theme: "system", tone: "light", navigate: () => {}, refresh: () => {} },
    }).body;
    expect(headsys).toContain("Dark");

    const index = readFileSync(new URL("../index.html", import.meta.url), "utf8");
    const match = index.match(/<script>([\s\S]*?)<\/script>/);
    expect(match).not.toBeNull();
    bag.set(STORAGE_KEY, "system");
    light = true;
    dataset.theme = "";
    content = "#12100e";
    new Function(match![1])();
    expect(dataset.theme).toBe("light");
    expect(content).toBe("#f5f2eb");
    bag.set(STORAGE_KEY, "dark");
    new Function(match![1])();
    expect(dataset.theme).toBe("dark");
    expect(content).toBe("#12100e");
  } finally {
    vi.unstubAllGlobals();
  }
});

it("syncs preferences via bootstrap, updatePreferences, SSE override and old-daemon fallback", async () => {
  const data = fixture();
  const dashboard = demodashboard(data);
  const harnesses = demoharnesses(data);
  const boot = (pref: Response) =>
    vi
      .fn()
      .mockResolvedValueOnce(
        Response.json({ status: "ready", version: "0.1.0", host: "h", harnesses: [], event_seq: 3 }),
      )
      .mockResolvedValueOnce(Response.json({ groups: [data.groups[0]] }))
      .mockResolvedValueOnce(Response.json({ templates: data.templates }))
      .mockResolvedValueOnce(Response.json({ providers: data.providers }))
      .mockResolvedValueOnce(Response.json({ harnesses }))
      .mockResolvedValueOnce(Response.json({ dashboard }))
      .mockResolvedValueOnce(Response.json({ hint: data.hint }))
      .mockResolvedValueOnce(pref)
      .mockResolvedValueOnce(Response.json({ dashboard }))
      .mockResolvedValueOnce(Response.json(view(data, data.groups[0])));

  try {
    vi.stubGlobal("fetch", boot(Response.json({ preferences: { theme: "light" } })));
    const synced = await load(new WorkshopClient(), empty());
    expect(synced.data.preferences).toEqual({ theme: "light" });

    vi.stubGlobal("fetch", boot(new Response("Not Found", { status: 404 })));
    const fallback = await load(new WorkshopClient(), empty());
    expect(fallback.data.preferences).toBeUndefined();

    const demo = new Store(fixture());
    expect(await demo.updatePreferences({ theme: "system" })).toBe(true);
    expect(demo.data.preferences).toEqual({ theme: "system" });

    const seen: unknown[] = [];
    const patcher = vi
      .fn()
      .mockResolvedValueOnce(Response.json({ preferences: { theme: "light" } }))
      .mockResolvedValueOnce(new Response("Not Found", { status: 404 }));
    vi.stubGlobal("fetch", patcher);
    const live = new Store(synced.data, new WorkshopClient("https://workshop.perish"), (snap) =>
      seen.push(snap.preferences),
    );
    expect(await live.updatePreferences({ theme: "light" })).toBe(true);
    expect(live.data.preferences).toEqual({ theme: "light" });
    expect(patcher).toHaveBeenCalledWith(
      "https://workshop.perish/api/v1/preferences",
      expect.objectContaining({ method: "PATCH", body: JSON.stringify({ theme: "light" }) }),
    );
    expect(await live.updatePreferences({ theme: "system" })).toBe(false);
    expect(live.data.preferences).toEqual({ theme: "system" });

    const pushed = applyEvent(live.data, {
      seq: live.data.seq + 1,
      group_id: null,
      at: "2026-12-21T08:30:00Z",
      payload: { type: "preferences_changed", data: { theme: "dark" } },
    });
    expect(pushed.preferences).toEqual({ theme: "dark" });
    expect(seen.at(-1)).toEqual({ theme: "system" });
  } finally {
    vi.unstubAllGlobals();
  }
});

it("wires App setopener to POST /api/local/open with toast feedback on error", async () => {
  const appsrc = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  expect(appsrc).toContain("setopener((target) => openpath(target, notify))");
  expect(appsrc).toContain("setopener(null)");

  const notices: { text: string; error?: boolean }[] = [];
  const warn = (text: string, error?: boolean) => notices.push({ text, error });
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(new Response(null, { status: 204 }))
    .mockResolvedValueOnce(Response.json({ error: "file not found" }, { status: 404 }))
    .mockRejectedValueOnce(new Error("daemon unreachable"));
  vi.stubGlobal("fetch", fetcher);
  try {
    await openpath({ path: "/Users/foo/bar.ts", line: 42, col: 3 }, warn);
    expect(fetcher).toHaveBeenNthCalledWith(1, "/api/local/open", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ path: "/Users/foo/bar.ts", line: 42, col: 3 }),
    });
    expect(notices).toEqual([]);

    await openpath({ path: "/Users/foo/missing.ts", reveal: true }, warn);
    await openpath({ path: "/Users/foo/offline.ts" }, warn);
    expect(notices).toEqual([
      { text: "file not found", error: true },
      { text: "daemon unreachable", error: true },
    ]);
  } finally {
    vi.unstubAllGlobals();
  }
});

it("classifies worker jank/freeze stalls, degrades cleanly, and flushes safely without dropping new events", async () => {
  expect(classify(499)).toBeNull();
  expect(classify(500)).toBe("jank");
  expect(classify(1999)).toBe("jank");
  expect(classify(2000)).toBe("freeze");

  vi.useFakeTimers();
  const stalls: string[] = [];
  const recovers: string[] = [];
  const sent: Array<{ type: string }> = [];
  class Fakeworker {
    onmessage: ((ev: { data: unknown }) => void) | null = null;
    onerror: (() => void) | null = null;
    terminate = vi.fn();
    "postMessage"(msg: { type: string }) {
      sent.push(msg);
    }
  }
  const workers: Fakeworker[] = [];
  vi.stubGlobal("Worker", function (this: unknown) {
    const inner = new Fakeworker();
    workers.push(inner);
    return inner;
  });
  vi.stubGlobal("Blob", class {});
  vi.stubGlobal("URL", { createObjectURL: () => "blob:test", revokeObjectURL: vi.fn() });
  const beat = new Heartbeat({
    onstall: (r) => stalls.push(r.kind),
    onrecover: (r) => recovers.push(`${r.kind}:${r.duration}`),
  });
  beat.start();
  expect(beat.mode()).toBe("worker");
  workers[0].onmessage?.({ data: { type: "ping", at: 1 } });
  expect(sent.some((m) => m.type === "pong")).toBe(true);
  workers[0].onmessage?.({ data: { type: "stall", kind: "freeze", since: 0, duration: 2400 } });
  workers[0].onmessage?.({ data: { type: "recover", kind: "freeze", since: 0, duration: 2600 } });
  expect(stalls).toEqual(["freeze"]);
  expect(recovers).toEqual(["freeze:2600"]);
  beat.stop();

  const stop = attachprobes({ emit: vi.fn() });
  stop();

  const ring = new Ring({
    getItem: () => null,
    setItem: () => {},
    removeItem: () => {},
    clear: () => {},
    key: () => null,
    length: 0,
  });
  ring.push("jank", { duration_ms: 700 });
  let resolve!: (value: Diagreceipt) => void;
  const sender = vi.fn(() => new Promise<Diagreceipt>((res) => (resolve = res)));
  const flusher = new Flusher({ ring, context: () => ({ session: "s1" }), sender });
  const p1 = flusher.flush();
  const p2 = flusher.flush();
  expect(sender).toHaveBeenCalledTimes(1);
  ring.push("freeze", { duration_ms: 2200 });
  resolve({ accepted: 1, total_stored: 1, path: "p" });
  expect(await p1).toBe(true);
  expect(await p2).toBe(true);
  expect(ring.size()).toBe(1);
  expect(ring.peek(1)[0].event.kind).toBe("freeze");
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("defaults telemetry to Physical Tokens and toggles Est. Quota Units", () => {
  const base = demodashboard(fixture());
  const b = (k: string, t = 1, n = 100) => ({
    key: k,
    label: k,
    turns: t,
    usage: { input: n, cached: 0, output: 0, total: n },
    duration_ms: 1000,
  });
  const models = "pi:deepseek-flash|agy-light|agy-standard|codex:gpt-6.3-astra".split("|").map((k) => b(k));
  const harnesses = [b("pi"), b("antigravity", 2, 200), b("codex")];
  const usage = { ...base.usage, turns: 4, total: b("t", 4, 400).usage, by_model: models, by_harness: harnesses };
  const dash = { ...base, usage };
  const raw = render(Telemetry, { props: { dashboard: dash } }).body;
  expect(raw).toMatch(/aria-pressed="true"[^>]*>Physical Tokens/);
  expect(raw).toMatch(/aria-pressed="false"[^>]*>Est\. Quota Units/);
  const quota = render(Telemetry, { props: { dashboard: dash, mode: "quota" } }).body;
  expect(quota).toMatch(/aria-pressed="true"[^>]*>Est\. Quota Units/);
  for (const s of [quotalegend, "3.7Ku", "25x"]) expect(quota).toContain(s);
});
