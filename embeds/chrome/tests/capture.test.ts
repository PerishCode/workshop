import { afterEach, describe, expect, it, vi } from "vitest";
import { domprobe, installprobe, readconsole, readnetwork } from "@/capture";
import { type Browser, dispatch } from "@/commands";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function makebrowser(taburl: string): Browser {
  const listeners: Array<
    (id: number, info: { status?: string }, tab: { id?: number; url?: string; title?: string }) => void
  > = [];
  const notify = (id: number, url: string) => {
    for (const listener of listeners) listener(id, { status: "complete" }, { id, url, title: "Loaded" });
  };
  return {
    tabs: {
      query: async () => [{ id: 12, url: taburl, title: "Workshop", active: true, windowId: 3 }],
      get: async (id) => ({ id, url: taburl, title: "Workshop", active: true, windowId: 3 }),
      update: async (id, props) => {
        const next = String(props.url ?? taburl);
        notify(id, next);
        return { id, url: next, title: "Loaded", status: "complete" };
      },
      create: async (props) => ({ id: 15, url: String(props.url), title: "New", active: true }),
      reload: async (id) => notify(id, taburl),
      captureVisibleTab: async () => "data:image/png;base64,QUJD",
      onUpdated: { addListener: (fn) => listeners.push(fn) },
    },
    scripting: {
      executeScript: (async ({ func }: { func: unknown }) => {
        if (func === installprobe) return [{ result: { installed: true, fresh: true } }];
        if (func === domprobe) return [{ result: { matched: true, text: "ok" } }];
        if (func === readconsole) return [{ result: { count: 0, entries: [] } }];
        return [{ result: { count: 0, failed: [] } }];
      }) as Browser["scripting"]["executeScript"],
    },
  };
}

describe("capture probes", () => {
  it("captures console output and truncates console reads cleanly", () => {
    const host: Record<string, unknown> = {
      addEventListener: () => {},
      fetch: async () => ({ ok: true, status: 200, statusText: "OK" }),
    };
    vi.stubGlobal("window", host);
    vi.stubGlobal("location", { href: "https://workshop.perish/app" });
    vi.stubGlobal("document", { title: "Workshop" });
    vi.stubGlobal("performance", { now: () => 10, getEntriesByType: () => [] });

    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(installprobe()).toEqual({ installed: true, fresh: true });
    expect(installprobe()).toEqual({ installed: true, fresh: false });

    console.error("boom", { code: 500 });
    console.warn("careful");
    expect(error).toHaveBeenCalledTimes(1);
    expect(warn).toHaveBeenCalledTimes(1);

    const out = readconsole(12000);
    expect(out.url).toBe("https://workshop.perish/app");
    expect(out.errors).toBe(1);
    expect(out.warnings).toBe(1);
    expect(out.entries[0].text).toContain("boom");
    expect(out.entries[1].text).toBe("careful");
  });

  it("captures failed fetch calls and resource errors", async () => {
    const fetchmock = vi.fn(async () => ({ ok: false, status: 502, statusText: "Bad Gateway" }));
    const host: Record<string, unknown> = { addEventListener: () => {}, fetch: fetchmock };
    const res = {
      initiatorType: "script",
      name: "https://workshop.perish/missing.js",
      responseStatus: 404,
      duration: 12,
    };
    vi.stubGlobal("window", host);
    vi.stubGlobal("location", { href: "https://workshop.perish/" });
    vi.stubGlobal("document", { title: "Workshop" });
    vi.stubGlobal("performance", { now: () => 25, getEntriesByType: () => [res] });

    installprobe();
    const wrapped = host.fetch as (url: string) => Promise<unknown>;
    await wrapped("https://workshop.perish/api/v1/health");

    const out = readnetwork();
    expect(out.count).toBe(2);
    expect(out.failed[0]).toMatchObject({ kind: "fetch", method: "GET", status: 502 });
    expect(out.failed[1]).toMatchObject({ kind: "script", url: "https://workshop.perish/missing.js", status: 404 });
  });

  it("builds bounded dom snapshots and reports missing selectors", () => {
    const button = {
      tagName: "BUTTON",
      id: "send",
      classList: ["primary"],
      textContent: "Send",
      getBoundingClientRect: () => ({ x: 10, y: 20, width: 80, height: 32 }),
    };
    const body = {
      tagName: "BODY",
      id: "",
      classList: [],
      textContent: "Hello ".repeat(50),
      outerHTML: `<body>${"<p>hi</p>".repeat(50)}</body>`,
      querySelectorAll: () => [button],
    };
    const styles = {
      display: "inline-flex",
      position: "relative",
      color: "rgb(255, 255, 255)",
      backgroundColor: "rgb(0, 0, 0)",
      fontSize: "14px",
      visibility: "visible",
    };
    vi.stubGlobal("window", { innerWidth: 1280, innerHeight: 800, scrollX: 0, scrollY: 40 });
    vi.stubGlobal("location", { href: "https://workshop.perish/" });
    vi.stubGlobal("document", {
      title: "Workshop",
      body,
      documentElement: body,
      querySelector: (selector: string) => (selector === "#missing" ? null : body),
    });
    vi.stubGlobal("HTMLElement", class {});
    vi.stubGlobal("getComputedStyle", () => styles);

    expect(domprobe("#missing").matched).toBe(false);
    const snap = domprobe(undefined, 100);
    expect(snap.matched).toBe(true);
    expect(snap.truncated).toBe(true);
    expect(snap.text.length).toBe(100);
    expect(snap.elements[0]).toMatchObject({ tag: "button", id: "send", text: "Send" });
  });
});

describe("command dispatch", () => {
  it("dispatches tabs, dom, screenshot, navigate, and reload through browser apis", async () => {
    const browser = makebrowser("https://workshop.perish");

    expect(await dispatch(browser, { id: "1", command: "tabs" })).toEqual({
      tabs: [{ id: 12, url: "https://workshop.perish", title: "Workshop", active: true, window_id: 3 }],
    });
    expect(await dispatch(browser, { id: "2", command: "dom" })).toEqual({
      tab_id: 12,
      matched: true,
      text: "ok",
    });
    expect(await dispatch(browser, { id: "3", command: "screenshot" })).toEqual({
      mime: "image/png",
      data_base64: "QUJD",
      tab_id: 12,
      url: "https://workshop.perish",
      title: "Workshop",
    });
    expect(await dispatch(browser, { id: "4", command: "navigate", url: "https://workshop.perish/x" })).toEqual({
      tab_id: 12,
      url: "https://workshop.perish/x",
      title: "Loaded",
      status: "complete",
    });
    expect(await dispatch(browser, { id: "5", command: "reload", tab_id: 12 })).toMatchObject({
      tab_id: 12,
      reloaded: true,
    });
  });

  it("rejects non-inspectable tabs and invalid navigate urls", async () => {
    const browser = makebrowser("chrome://settings");
    await expect(dispatch(browser, { id: "1", command: "dom" })).rejects.toThrow("not inspectable");
    await expect(dispatch(browser, { id: "2", command: "navigate", url: "chrome://settings" })).rejects.toThrow(
      "http or https",
    );
  });
});
