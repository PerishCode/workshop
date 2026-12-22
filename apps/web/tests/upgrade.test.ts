import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, type Daemonstatus } from "@workshop/client";
import App from "@/App.svelte";
import Header from "@/lib/components/Header.svelte";
import Upgrade from "@/lib/components/Upgrade.svelte";
import { fixture } from "@/lib/fixture";
import { jumptelemetry, navnext } from "@/lib/route";
import { clearreload, guardreload, safereload, singleflight } from "@/lib/daemon";
import { reconnect, Store, view } from "@/lib/store";
import Groupchat from "@/views/Groupchat.svelte";
import Groupdash from "@/views/Groupdash.svelte";
import { labelerror, labeltone } from "@/window/charter";

afterEach(() => vi.unstubAllGlobals());

function makedaemon(patch: Partial<Daemonstatus> = {}): Daemonstatus {
  return {
    status: "ready",
    version: "0.1.0",
    host: "workshop.perish",
    harnesses: ["codex", "antigravity"],
    boot_id: "boot-1",
    pid: 1001,
    started_at: "2026-12-17T13:00:00Z",
    upgrade_available: false,
    binary_changed: false,
    web_changed: false,
    upgrade_state: "idle",
    active_agents: 2,
    busy_agents: 0,
    busy_names: [],
    upgrade_error: null,
    ...patch,
  };
}

it("renders Upgrade banner states for idle, draining, restarting and stale web assets", () => {
  const upgrade = vi.fn();
  const reload = vi.fn();

  const hidden = render(Upgrade, { props: { daemon: makedaemon(), upgrade, reload } }).body;
  expect(hidden.replace(/<!--[\s\S]*?-->/g, "").trim()).toBe("");

  const ready = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        binary_changed: true,
        web_changed: true,
        busy_agents: 1,
        busy_names: ["Leader"],
        upgrade_error: "timed out waiting for Leader",
      }),
      upgrade,
      reload,
    },
  }).body;
  for (const label of [
    "Upgrade",
    "Leader",
    "timed out waiting for Leader",
    "Upgrade When Idle",
    "Graceful Upgrade",
    "Force Upgrade",
  ]) {
    expect(ready).toContain(label);
  }

  const queued = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        binary_changed: true,
        upgrade_state: "queued",
        busy_agents: 1,
        busy_names: ["Ada"],
      }),
      upgrade,
      cancel: vi.fn(),
      reload,
    },
  }).body;
  for (const label of ["Queued", "Ada", "Cancel", "Force Restart"]) expect(queued).toContain(label);

  const webonly = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: false,
        binary_changed: false,
        web_changed: true,
        web_version: "2.0-100",
      }),
      stale: true,
      upgrade,
      reload,
    },
  }).body;
  expect(webonly).toContain("Web Updated");
  expect(webonly).toContain("Reload");
  expect(webonly).not.toContain("Graceful Upgrade");
  expect(webonly).not.toContain("Force Upgrade");

  const draining = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        upgrade_state: "draining",
        busy_agents: 1,
        busy_names: ["Ada"],
      }),
      upgrade,
      reload,
    },
  }).body;
  for (const label of ["Draining", "Ada", "Force Restart"]) expect(draining).toContain(label);

  const restarting = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        web_changed: true,
        upgrade_state: "restarting",
      }),
      upgrade,
      reload,
    },
  }).body;
  for (const label of ["Restarting", "restarting in place", "reload prompt"]) expect(restarting).toContain(label);

  const updated = render(Upgrade, {
    props: {
      daemon: makedaemon({ boot_id: "boot-2" }),
      stale: true,
      upgrade,
      reload,
    },
  }).body;
  for (const label of ["Web Updated", "Reload"]) expect(updated).toContain(label);

  const header = render(Header, {
    props: {
      status: "Live",
      busy: false,
      surface: "group",
      tone: "dark",
      navigate: vi.fn(),
      refresh: vi.fn(),
      check: vi.fn(),
    },
  }).body;
  expect(header).toContain("Workspace");
  expect(header).toContain("Settings");
});

it("promotes hot upgrade over idle queueing when hot_upgrade_ready is set", () => {
  const upgrade = vi.fn();
  const hot = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        binary_changed: true,
        web_changed: true,
        hot_upgrade_ready: true,
        busy_agents: 2,
        busy_names: ["Ada", "Leader"],
      }),
      upgrade,
    },
  }).body;
  for (const label of ["Hot Upgrade", "uninterrupted", "Force Upgrade", "Ada"]) expect(hot).toContain(label);
  expect(hot).not.toContain("Upgrade When Idle");
  expect(hot).not.toContain("Graceful Upgrade");

  const failed = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        binary_changed: true,
        hot_upgrade_ready: true,
        busy_agents: 1,
        busy_names: ["Ada"],
        upgrade_error: "boom",
      }),
      upgrade,
    },
  }).body;
  expect(failed).toContain(">Upgrade<");
  expect(failed).toContain("Hot Upgrade");

  const queued = render(Upgrade, {
    props: {
      daemon: makedaemon({
        upgrade_available: true,
        hot_upgrade_ready: true,
        upgrade_state: "queued",
        busy_agents: 1,
        busy_names: ["Ada"],
      }),
      upgrade,
      cancel: vi.fn(),
    },
  }).body;
  for (const label of ["Queued", "Hot Upgrade Now", "Cancel", "Force Restart"]) expect(queued).toContain(label);

  const cold = render(Upgrade, {
    props: {
      daemon: makedaemon({ upgrade_available: true, upgrade_state: "queued", busy_agents: 1, busy_names: ["Ada"] }),
      upgrade,
      cancel: vi.fn(),
    },
  }).body;
  expect(cold).not.toContain("Hot Upgrade Now");

  const restarting = render(Upgrade, {
    props: {
      daemon: makedaemon({ upgrade_available: true, hot_upgrade_ready: true, upgrade_state: "restarting" }),
      upgrade,
    },
  }).body;
  expect(restarting).toContain("Hot upgrade in progress");
  expect(restarting).not.toContain("restarting in place");
});

it("triggers graceful and force upgrades and checks daemon status via Store", async () => {
  const hotdemo = new Store(fixture());
  expect(await hotdemo.upgrade("hot")).toBe(true);
  expect(hotdemo.data.daemon?.upgrade_state).toBe("restarting");
  const demo = new Store(fixture());
  expect(await demo.upgrade("idle")).toBe(true);
  expect(demo.data.daemon?.upgrade_state).toBe("queued");
  expect(await demo.cancelupgrade()).toBe(true);
  expect(demo.data.daemon?.upgrade_state).toBe("idle");
  expect(await demo.upgrade(false)).toBe(true);
  expect(demo.data.daemon?.upgrade_state).toBe("draining");
  expect(await demo.upgrade(true)).toBe(true);
  expect(demo.data.daemon?.upgrade_state).toBe("restarting");

  const next = makedaemon({ upgrade_available: true, upgrade_state: "draining" });
  const queued = makedaemon({ upgrade_available: true, upgrade_state: "queued" });
  const cancelled = makedaemon({ upgrade_available: true, upgrade_state: "idle" });
  const forced = makedaemon({ upgrade_available: true, upgrade_state: "restarting" });
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json({ accepted: true, daemon: queued }))
    .mockResolvedValueOnce(Response.json({ cancelled: true, daemon: cancelled }))
    .mockResolvedValueOnce(Response.json({ accepted: true, daemon: next }))
    .mockResolvedValueOnce(Response.json({ accepted: true, daemon: forced }))
    .mockResolvedValueOnce(Response.json(makedaemon({ boot_id: "boot-2" })));
  vi.stubGlobal("fetch", fetcher);

  const notify = vi.fn();
  const live = new Store(fixture(), new WorkshopClient("https://workshop.perish"), vi.fn(), notify);
  expect(await live.upgrade("idle")).toBe(true);
  expect(live.data.daemon?.upgrade_state).toBe("queued");
  expect(await live.cancelupgrade()).toBe(true);
  expect(live.data.daemon?.upgrade_state).toBe("idle");
  expect(await live.upgrade(false)).toBe(true);
  expect(live.data.daemon?.upgrade_state).toBe("draining");
  expect(await live.upgrade(true)).toBe(true);
  expect(live.data.daemon?.upgrade_state).toBe("restarting");
  await live.check();
  expect(live.data.daemon?.boot_id).toBe("boot-2");
  expect(fetcher.mock.calls.map((call) => call[0])).toEqual([
    "https://workshop.perish/api/v1/daemon/upgrade",
    "https://workshop.perish/api/v1/daemon/upgrade",
    "https://workshop.perish/api/v1/daemon/upgrade",
    "https://workshop.perish/api/v1/daemon/upgrade",
    "https://workshop.perish/api/v1/daemon",
  ]);
  expect(notify).toHaveBeenCalledWith("Upgrade queued for idle");
  expect(notify).toHaveBeenCalledWith("Upgrade cancelled");
  expect(notify).toHaveBeenCalledWith("Graceful upgrade triggered");
  expect(notify).toHaveBeenCalledWith("Force upgrade triggered");
});

it("refreshes snapshot and signals reload when boot_id changes on reconnect", async () => {
  const same = makedaemon({ boot_id: "boot-1", web_changed: true });
  const upgraded = makedaemon({ boot_id: "boot-2", web_changed: false });
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json(same))
    .mockResolvedValueOnce(Response.json(upgraded))
    .mockResolvedValueOnce(Response.json({ ...upgraded, boot_id: "boot-3" }));
  vi.stubGlobal("fetch", fetcher);

  const api = new WorkshopClient("https://workshop.perish");
  const refresh = vi.fn();
  const notify = vi.fn();
  const apply = vi.fn();

  const unchanged = await reconnect(api, same, refresh, notify, apply);
  expect(unchanged).toEqual({ upgraded: false, reload: false });
  expect(refresh).not.toHaveBeenCalled();
  expect(notify).not.toHaveBeenCalled();
  expect(apply).toHaveBeenCalledWith(same);

  const withweb = await reconnect(api, same, refresh, notify, apply);
  expect(withweb).toEqual({ upgraded: true, reload: true });
  expect(refresh).toHaveBeenCalledTimes(1);
  expect(notify).toHaveBeenCalledWith("workshopd upgraded in place and resumed");

  const withoutweb = await reconnect(api, upgraded, refresh, notify, apply);
  expect(withoutweb).toEqual({ upgraded: true, reload: false });
  expect(refresh).toHaveBeenCalledTimes(2);
});

it("renders de-dashboarded Groupdash with lightweight cards, labels, collapsible bylaws, and telemetry jump", async () => {
  expect(labelerror("bad space")).toBeTruthy();
  expect(labelerror("-leading")).toBeTruthy();
  expect(labelerror("a".repeat(33))).toBeTruthy();
  expect(labelerror("resident", ["resident"])).toBe("Label already added");
  expect(labelerror("domain:infra", [])).toBeUndefined();
  expect(labeltone("resident")).toBe("ok");
  expect(labeltone("routing:light-canary")).toBe("warn");

  const data = fixture();
  const store = new Store(data);
  await store.updateGroup("release", { add_labels: ["resident", "routing:light-canary"] });
  expect(store.data.groups[0].labels).toEqual(["resident", "routing:light-canary"]);
  await store.updateGroup("release", { remove_labels: ["routing:light-canary"] });
  expect(store.data.groups[0].labels).toEqual(["resident"]);

  const detail = view(store.data, store.data.groups[0]);
  const collapsed = render(Groupdash, {
    props: {
      store,
      detail,
      data: store.data,
      inspect: vi.fn(),
      openagent: vi.fn(),
      opentelemetry: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  for (const label of [
    "Telemetry ↗",
    "Group Labels",
    "resident",
    "ephemeral",
    "core-business",
    "routing:light-canary",
    "inspect:auto",
    "Add Label",
    "Group Scope &amp; Bylaws",
    "Expand",
  ]) {
    expect(collapsed).toContain(label);
  }
  for (const absent of [
    "Group dashboard tabs",
    ">Metrics<",
    "Track Mix",
    "data-chart",
    "Secretary Desk",
    "Session Sync Status",
  ]) {
    expect(collapsed).not.toContain(absent);
  }

  const expanded = render(Groupdash, {
    props: {
      store,
      detail,
      data: store.data,
      bylaws: true,
      inspect: vi.fn(),
      openagent: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  for (const label of ["Group Scope &amp; Bylaws", "Session Sync Status", "Leader View", "Worker View"]) {
    expect(expanded).toContain(label);
  }

  const jumped = jumptelemetry({ surface: "group", lastdesk: "group", scope: "" }, "release");
  expect(jumped).toEqual({ surface: "dashboard", lastdesk: "group", scope: "release", tab: "telemetry" });
  const reset = navnext(jumped, "dashboard");
  expect(reset).toEqual({ surface: "dashboard", lastdesk: "group", scope: "", tab: "telemetry", refresh: true });
  const clean = navnext({ surface: "group", lastdesk: "group", scope: "" }, "dashboard");
  expect(clean).toEqual({ surface: "dashboard", lastdesk: "group", scope: "", refresh: false });
  expect(navnext({ surface: "dashboard", lastdesk: "board", scope: "" }, "workspace").surface).toBe("board");

  const appsrc = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  expect(appsrc).toContain("navnext(");
  expect(appsrc).toContain("jumptelemetry(");
  expect(appsrc).toContain("{opentelemetry}");
  expect(appsrc).toContain("openchannels=");
  expect(appsrc).toContain("<Channels");
  expect(appsrc).toContain("openharnesses=");
  expect(appsrc).toContain("opentemplates=");

  const chatlabeled = render(Groupchat, {
    props: { store, detail, inspect: vi.fn(), add: vi.fn() },
  }).body;
  expect(chatlabeled).toContain("resident");
  const emptydetail = view(store.data, store.data.groups[1]);
  const chatplain = render(Groupchat, {
    props: {
      store,
      detail: emptydetail,
      inspect: vi.fn(),
      add: vi.fn(),
    },
  }).body;
  expect(chatplain).not.toContain("resident");
});

it("ships zero-FOUC frame-0 boot markup and gates App behind Splash until initial load settles", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const script = html.match(/<script>([\s\S]*?)<\/script>/)?.[1] ?? "";
  const style = html.match(/<style>([\s\S]*?)<\/style>/)?.[1] ?? "";
  const appbox = html.match(/<div id="app">([\s\S]*?)<\/div>\s*<script/i)?.[1] ?? "";
  expect(script).toContain('localStorage.getItem("workshop.theme")');
  expect(script).toContain("#f4eee3");
  expect(script).toContain("#12100e");
  for (const token of [
    'html[data-tone="light"]',
    "prefers-reduced-motion: reduce",
    "#12100e",
    "#171411",
    "#f4ead9",
    "#b5a48f",
    "#eb8a44",
    "#f4eee3",
    "#ebe2d2",
    "#221b15",
    "#5d4e40",
    "#a83c17",
  ]) {
    expect(style).toContain(token);
  }
  for (const mark of ['role="status"', "<svg", "Workshop", "Loading workspace…"]) {
    expect(appbox).toContain(mark);
  }

  const main = readFileSync(new URL("../src/main.ts", import.meta.url), "utf8");
  expect(main).toContain("target.replaceChildren()");
  expect(main.indexOf("target.replaceChildren()")).toBeLessThan(main.indexOf("mount(App"));

  vi.stubGlobal(
    "fetch",
    vi.fn(() => new Promise(() => {})),
  );
  const booting = render(App).body;
  expect(booting).toContain('role="status"');
  expect(booting).toContain("Loading workspace…");
  expect(booting).toContain("<svg");
  expect(booting).not.toContain("No groups");

  const settled = render(App, { props: { ready: true } }).body;
  expect(settled).toContain("No groups");
  expect(settled).not.toContain("Loading workspace…");

  const appsrc = readFileSync(new URL("../src/App.svelte", import.meta.url), "utf8");
  expect(appsrc).toContain("let booting = $state(true);");
  expect(appsrc).toContain("booting = false;");
  expect(appsrc).toContain("<Splash");
});

it("guards reload loops per web_version and deduplicates concurrent reconnect/load calls", async () => {
  clearreload();
  const map = new Map<string, string>();
  const storage = {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => void map.set(k, v),
    removeItem: (k: string) => void map.delete(k),
    clear: () => map.clear(),
    key: () => null,
    length: 0,
  };
  const reload = vi.fn();
  expect(safereload("v2", { storage, now: 1000, reload })).toBe(true);
  expect(safereload("v2", { storage, now: 2000, reload })).toBe(false);
  expect(reload).toHaveBeenCalledTimes(1);
  expect(guardreload("v2", { storage, now: 62000 })).toBe(true);
  expect(guardreload("v3", { storage, now: 63000 })).toBe(true);
  expect(guardreload("v4", { storage, now: 64000 })).toBe(false);

  let calls = 0;
  let done!: () => void;
  const run = singleflight(() => {
    calls += 1;
    return new Promise<void>((resolve) => (done = resolve));
  });
  const a = run();
  const b = run();
  expect(a).toBe(b);
  expect(calls).toBe(1);
  done();
  await Promise.all([a, b]);
  clearreload();
});
