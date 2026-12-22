export type Logentry = {
  level: string;
  text: string;
  timestamp: string;
  source?: string;
};

export type Netentry = {
  kind: string;
  method: string;
  url: string;
  status: number;
  "status_text"?: string;
  error?: string;
  "duration_ms": number;
  timestamp: string;
};

export type Probestate = {
  installed: boolean;
  logs: Logentry[];
  requests: Netentry[];
};

export type Elementbox = {
  tag: string;
  id: string | null;
  classes: string[];
  text: string;
  rect: { x: number; y: number; width: number; height: number };
  styles: {
    display: string;
    position: string;
    color: string;
    "background_color": string;
    "font_size": string;
    visibility: string;
  };
};

export type Domsnapshot = {
  url: string;
  title: string;
  viewport: { width: number; height: number; "scroll_x": number; "scroll_y": number };
  selector: string | null;
  matched: boolean;
  text: string;
  html: string;
  truncated: boolean;
  elements: Elementbox[];
};

export function installprobe(): { installed: boolean; fresh: boolean } {
  const key = "__workshopProbe";
  const host = window as unknown as Record<string, Probestate | undefined>;
  if (host[key]?.installed) return { installed: true, fresh: false };
  const state: Probestate = { installed: true, logs: [], requests: [] };
  host[key] = state;

  const stringify = (item: unknown): string => {
    if (typeof item === "string") return item;
    if (item instanceof Error) return item.stack || item.message;
    try {
      return JSON.stringify(item);
    } catch {
      return String(item);
    }
  };

  const format = (args: unknown[]): string => args.map(stringify).join(" ").slice(0, 2000);

  const pushlog = (level: string, text: string, source?: string): void => {
    state.logs.push({ level, text: text.slice(0, 2000), timestamp: new Date().toISOString(), source });
    while (state.logs.length > 200) state.logs.shift();
  };

  const recordnet = (
    kind: string,
    method: string,
    url: string,
    status: number,
    statustext: string | undefined,
    error: string | undefined,
    started: number,
  ): void => {
    const duration = started > 0 ? Math.round(performance.now() - started) : 0;
    const entry: Netentry = { kind, method, url, status, duration_ms: duration, timestamp: new Date().toISOString() };
    if (statustext !== undefined) entry.status_text = statustext;
    if (error !== undefined) entry.error = error;
    state.requests.push(entry);
    while (state.requests.length > 200) state.requests.shift();
  };

  for (const level of ["error", "warn", "log", "info"] as const) {
    const orig = console[level].bind(console);
    console[level] = (...args: unknown[]) => {
      pushlog(level, format(args), "console");
      orig(...args);
    };
  }

  window.addEventListener("error", (event: ErrorEvent) => {
    const target = event.target as { src?: string; href?: string; "tagName"?: string } | null;
    if (target && (target.src || target.href)) {
      const url = target.src || target.href || "";
      pushlog("error", `resource failed: ${target.tagName || "element"} ${url}`, "resource");
      recordnet("resource", "GET", url, 0, undefined, "resource load error", 0);
      return;
    }
    const loc = event.filename ? `${event.filename}:${event.lineno}:${event.colno}` : "window";
    pushlog("error", event.message || "uncaught error", loc);
  });

  window.addEventListener("unhandledrejection", (event: PromiseRejectionEvent) => {
    const reason = event.reason;
    const text = reason instanceof Error ? reason.stack || reason.message : format([reason]);
    pushlog("error", `unhandled rejection: ${text}`, "promise");
  });

  const hookfetch = (): void => {
    if (typeof window.fetch !== "function") return;
    const orig = window.fetch.bind(window);
    window.fetch = async (input: RequestInfo | URL, init?: RequestInit) => {
      const started = performance.now();
      const url = typeof input === "string" ? input : input instanceof URL ? input.toString() : input.url;
      const fallback = typeof input === "object" && "method" in input ? input.method : "GET";
      const method = (init?.method || fallback || "GET").toString().toUpperCase();
      try {
        const res = await orig(input, init);
        if (!res.ok) recordnet("fetch", method, url, res.status, res.statusText, undefined, started);
        return res;
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        recordnet("fetch", method, url, 0, undefined, message, started);
        throw err;
      }
    };
  };

  const hookxhr = (): void => {
    if (typeof XMLHttpRequest !== "function") return;
    const meta = new WeakMap<XMLHttpRequest, { method: string; url: string; started: number }>();
    const origopen = XMLHttpRequest.prototype.open;
    const origsend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function (method: string, url: string | URL, ...rest: unknown[]) {
      meta.set(this, { method: String(method).toUpperCase(), url: String(url), started: 0 });
      return origopen.apply(this, [method, url, ...rest] as never);
    };
    XMLHttpRequest.prototype.send = function (...rest: unknown[]) {
      const info = meta.get(this);
      if (!info) return origsend.apply(this, rest as never);
      info.started = performance.now();
      this.addEventListener("loadend", () => {
        if (this.status > 0 && this.status < 400) return;
        recordnet("xhr", info.method, info.url, this.status, this.statusText, undefined, info.started);
      });
      return origsend.apply(this, rest as never);
    };
  };

  hookfetch();
  hookxhr();
  return { installed: true, fresh: true };
}

export function readconsole(maxchars = 12000): {
  url: string;
  title: string;
  count: number;
  errors: number;
  warnings: number;
  truncated: boolean;
  entries: Logentry[];
} {
  const host = window as unknown as Record<string, Probestate | undefined>;
  const logs = host.__workshopProbe?.logs ?? [];
  const limit = Math.max(100, Math.min(200000, Math.floor(maxchars || 12000)));
  const entries: Logentry[] = [];
  let used = 0;
  let truncated = false;
  for (let idx = logs.length - 1; idx >= 0; idx -= 1) {
    const entry = logs[idx];
    const size = entry.text.length + (entry.source?.length ?? 0) + 48;
    if (entries.length > 0 && used + size > limit) {
      truncated = true;
      break;
    }
    entries.unshift(entry);
    used += size;
  }
  const errors = entries.filter((entry) => entry.level === "error").length;
  const warnings = entries.filter((entry) => entry.level === "warn").length;
  return { url: location.href, title: document.title, count: entries.length, errors, warnings, truncated, entries };
}

export function readnetwork(): {
  url: string;
  title: string;
  count: number;
  failed: Netentry[];
} {
  const host = window as unknown as Record<string, Probestate | undefined>;
  const captured = [...(host.__workshopProbe?.requests ?? [])];
  const seen = new Set(captured.map((item) => `${item.method}:${item.url}:${item.status}`));
  const resources = performance.getEntriesByType("resource") as Array<
    PerformanceResourceTiming & { "responseStatus"?: number }
  >;
  for (const res of resources) {
    const status = typeof res.responseStatus === "number" ? res.responseStatus : 0;
    if (status < 400) continue;
    const marker = `GET:${res.name}:${status}`;
    if (seen.has(marker)) continue;
    seen.add(marker);
    captured.push({
      kind: res.initiatorType || "resource",
      method: "GET",
      url: res.name,
      status,
      duration_ms: Math.round(res.duration),
      timestamp: new Date().toISOString(),
    });
  }
  return { url: location.href, title: document.title, count: captured.length, failed: captured };
}

export function domprobe(selector?: string | null, maxchars = 12000): Domsnapshot {
  const limit = Math.max(100, Math.min(200000, Math.floor(maxchars || 12000)));
  const viewport = {
    width: window.innerWidth,
    height: window.innerHeight,
    scroll_x: window.scrollX,
    scroll_y: window.scrollY,
  };
  const root = selector ? document.querySelector(selector) : document.body || document.documentElement;
  if (!root) {
    return {
      url: location.href,
      title: document.title,
      viewport,
      selector: selector ?? null,
      matched: false,
      text: "",
      html: "",
      truncated: false,
      elements: [],
    };
  }
  const rawtext = (root instanceof HTMLElement ? root.innerText : root.textContent) || "";
  const rawhtml = root.outerHTML || "";
  const truncated = rawtext.length > limit || rawhtml.length > limit;
  const query = "h1,h2,h3,nav,main,header,footer,aside,section,form,button,a,input,textarea,select,[role]";
  const queried = Array.from(root.querySelectorAll(query));
  const candidates = selector ? [root, ...queried] : queried;
  const elements: Elementbox[] = [];
  for (const el of candidates) {
    if (elements.length >= 60) break;
    const rect = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    const box = {
      x: Math.round(rect.x),
      y: Math.round(rect.y),
      width: Math.round(rect.width),
      height: Math.round(rect.height),
    };
    const styles = {
      display: style.display,
      position: style.position,
      color: style.color,
      background_color: style.backgroundColor,
      font_size: style.fontSize,
      visibility: style.visibility,
    };
    const label = ((el instanceof HTMLElement ? el.innerText : el.textContent) || "").trim().slice(0, 160);
    elements.push({
      tag: el.tagName.toLowerCase(),
      id: el.id || null,
      classes: Array.from(el.classList).slice(0, 8),
      text: label,
      rect: box,
      styles,
    });
  }
  return {
    url: location.href,
    title: document.title,
    viewport,
    selector: selector ?? null,
    matched: true,
    text: rawtext.slice(0, limit),
    html: rawhtml.slice(0, limit),
    truncated,
    elements,
  };
}
