import { domprobe, installprobe, readconsole, readnetwork } from "./capture.js";
import type { Chrometab } from "./chrome.js";
import { clampchars, inspectable, type Request, stripscreenshot, type Tab } from "./protocol.js";

export type Browser = {
  tabs: {
    query: (query: Record<string, unknown>) => Promise<Chrometab[]>;
    get: (id: number) => Promise<Chrometab>;
    update: (id: number, props: Record<string, unknown>) => Promise<Chrometab>;
    create: (props: Record<string, unknown>) => Promise<Chrometab>;
    reload: (id: number) => Promise<void>;
    "captureVisibleTab": (windowid: number, options: { format: "png" }) => Promise<string>;
    "onUpdated": {
      "addListener": (listener: (id: number, info: { status?: string }, tab: Chrometab) => void) => void;
      "removeListener"?: (listener: (id: number, info: { status?: string }, tab: Chrometab) => void) => void;
    };
  };
  scripting: {
    "executeScript": <T>(injection: {
      target: { "tabId": number };
      world?: "MAIN" | "ISOLATED";
      "injectImmediately"?: boolean;
      func: (...args: never[]) => T;
      args?: unknown[];
    }) => Promise<Array<{ result?: T }>>;
  };
};

export async function listtabs(browser: Browser): Promise<Tab[]> {
  const raw = await browser.tabs.query({});
  const tabs: Tab[] = [];
  for (const item of raw) {
    if (typeof item.id !== "number") continue;
    const entry: Tab = {
      id: item.id,
      url: item.url ?? "",
      title: item.title ?? "",
      active: Boolean(item.active),
    };
    if (typeof item.windowId === "number") entry.window_id = item.windowId;
    tabs.push(entry);
  }
  return tabs;
}

export async function ensureprobe(browser: Browser, id: number): Promise<void> {
  await browser.scripting.executeScript({
    target: { tabId: id },
    world: "MAIN",
    injectImmediately: true,
    func: installprobe,
  });
}

export async function dispatch(browser: Browser, request: Request): Promise<unknown> {
  if (request.command === "tabs") return { tabs: await listtabs(browser) };
  if (request.command === "navigate") return navigate(browser, request);
  const tab = await resolvetab(browser, request.tab_id);
  const id = tab.id;
  if (typeof id !== "number") throw new Error("tab has no id");
  if (request.command === "reload") return reload(browser, id);
  if (request.command === "screenshot") return screenshot(browser, tab, id);
  if (!inspectable(tab.url ?? "")) throw new Error(`tab ${id} URL is not inspectable: ${tab.url ?? ""}`);
  await ensureprobe(browser, id);
  if (request.command === "dom") {
    const limit = clampchars(request.max_chars);
    const out = await run(browser, id, domprobe, [request.selector ?? null, limit]);
    return { tab_id: id, ...out };
  }
  if (request.command === "console") {
    const limit = clampchars(request.max_chars);
    const out = await run(browser, id, readconsole, [limit]);
    return { tab_id: id, ...out };
  }
  if (request.command === "network") {
    const out = await run(browser, id, readnetwork, []);
    return { tab_id: id, ...out };
  }
  throw new Error(`unsupported command: ${request.command}`);
}

async function resolvetab(browser: Browser, requested?: number): Promise<Chrometab> {
  if (typeof requested === "number") return browser.tabs.get(requested);
  const current = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  if (current[0]) return current[0];
  const anyactive = await browser.tabs.query({ active: true });
  if (anyactive[0]) return anyactive[0];
  const all = await browser.tabs.query({});
  if (all[0]) return all[0];
  throw new Error("no open browser tabs");
}

async function run<T>(browser: Browser, id: number, func: (...args: never[]) => T, args: unknown[]): Promise<T> {
  const results = await browser.scripting.executeScript({
    target: { tabId: id },
    world: "MAIN",
    func,
    args,
  });
  const first = results[0];
  if (!first || first.result === undefined) throw new Error(`script returned no result for tab ${id}`);
  return first.result;
}

async function screenshot(browser: Browser, tab: Chrometab, id: number): Promise<unknown> {
  let target = tab;
  if (!target.active) target = await browser.tabs.update(id, { active: true });
  if (typeof target.windowId !== "number") throw new Error(`tab ${id} has no windowId`);
  const dataurl = await browser.tabs.captureVisibleTab(target.windowId, { format: "png" });
  return {
    mime: "image/png",
    data_base64: stripscreenshot(dataurl),
    tab_id: id,
    url: target.url ?? "",
    title: target.title ?? "",
  };
}

async function navigate(browser: Browser, request: Request): Promise<unknown> {
  const url = request.url?.trim();
  if (!url || !inspectable(url)) throw new Error("navigate requires an http or https url");
  const target = await resolvenavigate(browser, request.tab_id);
  if (typeof target === "number") {
    const done = waitload(browser, target);
    await browser.tabs.update(target, { url });
    const final = await done;
    return { tab_id: target, url: final.url ?? url, title: final.title ?? "", status: final.status ?? "complete" };
  }
  const created = await browser.tabs.create({ url });
  const id = created.id;
  if (typeof id !== "number") throw new Error("navigated tab has no id");
  const final = created.status === "complete" ? created : await waitload(browser, id);
  return { tab_id: id, url: final.url ?? url, title: final.title ?? "", status: final.status ?? "complete" };
}

async function resolvenavigate(browser: Browser, requested?: number): Promise<number | undefined> {
  if (typeof requested === "number") return requested;
  const current = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  return typeof current[0]?.id === "number" ? current[0].id : undefined;
}

async function reload(browser: Browser, id: number): Promise<unknown> {
  const done = waitload(browser, id);
  await browser.tabs.reload(id);
  const final = await done;
  return { tab_id: id, url: final.url ?? "", title: final.title ?? "", reloaded: true };
}

async function waitload(browser: Browser, id: number, timeout = 8000): Promise<Chrometab> {
  return new Promise((resolve) => {
    let settled = false;
    const listener = (updated: number, info: { status?: string }, tab: Chrometab) => {
      if (updated === id && info.status === "complete") finish(tab);
    };
    const finish = (tab: Chrometab) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      browser.tabs.onUpdated.removeListener?.(listener);
      resolve(tab);
    };
    const timer = setTimeout(async () => {
      try {
        finish(await browser.tabs.get(id));
      } catch {
        finish({ id });
      }
    }, timeout);
    browser.tabs.onUpdated.addListener(listener);
  });
}
