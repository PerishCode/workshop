export type Stallkind = "jank" | "freeze";

export interface Stallreport {
  kind: Stallkind;
  started: string;
  duration: number;
  route?: string;
  boot?: string;
  web?: string;
  active: boolean;
}

export interface Beatoptions {
  interval?: number;
  jank?: number;
  freeze?: number;
  onstall?: (report: Stallreport) => void;
  onrecover?: (report: Stallreport) => void;
}

export interface Beatcontext {
  route?: string;
  boot?: string;
  web?: string;
}

export function classify(elapsed: number, jank = 500, freeze = 2000): Stallkind | null {
  if (elapsed >= freeze) return "freeze";
  if (elapsed >= jank) return "jank";
  return null;
}

function workersource(): string {
  return [
    "let timer = null;",
    "let interval = 250;",
    "let jank = 500;",
    "let freeze = 2000;",
    "let last = Date.now();",
    "let stalled = false;",
    "let since = 0;",
    "let peak = 0;",
    "let reported = null;",
    "let ctx = {};",
    "function level(ms) {",
    "  if (ms >= freeze) return 'freeze';",
    "  if (ms >= jank) return 'jank';",
    "  return null;",
    "}",
    "function tick() {",
    "  const now = Date.now();",
    "  const gap = now - last;",
    "  const kind = level(gap);",
    "  if (kind) {",
    "    if (!stalled) { stalled = true; since = last; peak = gap; }",
    "    else if (gap > peak) { peak = gap; }",
    "    if (reported !== kind) {",
    "      reported = kind;",
    "      self.postMessage({ type: 'stall', kind, since, duration: peak, ctx });",
    "    }",
    "  }",
    "  self.postMessage({ type: 'ping', at: now });",
    "}",
    "self.onmessage = function(ev) {",
    "  const msg = ev.data || {};",
    "  if (msg.type === 'start') {",
    "    interval = msg.interval || 250;",
    "    jank = msg.jank || 500;",
    "    freeze = msg.freeze || 2000;",
    "    last = Date.now();",
    "    if (timer) clearInterval(timer);",
    "    timer = setInterval(tick, interval);",
    "    return;",
    "  }",
    "  if (msg.type === 'ctx') { ctx = msg.ctx || {}; return; }",
    "  if (msg.type === 'pong') {",
    "    const now = Date.now();",
    "    const gap = Math.max(peak, now - last);",
    "    last = now;",
    "    if (stalled) {",
    "      const kind = level(gap) || reported || 'jank';",
    "      const started = since || (now - gap);",
    "      stalled = false;",
    "      since = 0;",
    "      peak = 0;",
    "      reported = null;",
    "      self.postMessage({ type: 'recover', kind, since: started, duration: gap, ctx });",
    "    }",
    "    return;",
    "  }",
    "  if (msg.type === 'stop') {",
    "    if (timer) { clearInterval(timer); timer = null; }",
    "  }",
    "};",
  ].join("\n");
}

function buildreport(kind: Stallkind, since: number, duration: number, active: boolean, ctx: Beatcontext): Stallreport {
  return {
    kind,
    started: new Date(since).toISOString(),
    duration: Math.round(duration),
    route: ctx.route,
    boot: ctx.boot,
    web: ctx.web,
    active,
  };
}

export class Heartbeat {
  private worker?: Worker;
  private url?: string;
  private timer?: ReturnType<typeof setInterval>;
  private ctx: Beatcontext = {};
  private last = 0;
  private running = false;
  private readonly interval: number;
  private readonly jank: number;
  private readonly freeze: number;
  private readonly options: Beatoptions;

  constructor(options: Beatoptions = {}) {
    this.options = options;
    this.interval = options.interval ?? 250;
    this.jank = options.jank ?? 500;
    this.freeze = options.freeze ?? 2000;
  }

  mode(): "worker" | "timer" | "idle" {
    if (!this.running) return "idle";
    return this.worker ? "worker" : "timer";
  }

  sync(next: Beatcontext): void {
    this.ctx = { ...this.ctx, ...next };
    this.worker?.postMessage({ type: "ctx", ctx: this.ctx });
  }

  start(): void {
    if (this.running) return;
    this.running = true;
    if (this.spawn()) return;
    this.fallback();
  }

  private spawn(): boolean {
    if (typeof Worker === "undefined" || typeof Blob === "undefined") return false;
    if (typeof URL === "undefined" || typeof URL.createObjectURL !== "function") return false;
    try {
      const blob = new Blob([workersource()], { type: "text/javascript" });
      const url = URL.createObjectURL(blob);
      const worker = new Worker(url);
      this.url = url;
      this.worker = worker;
      worker.onmessage = (ev: MessageEvent) => this.handle(ev.data);
      worker.onerror = () => this.degrade();
      worker.postMessage({ type: "ctx", ctx: this.ctx });
      worker.postMessage({ type: "start", interval: this.interval, jank: this.jank, freeze: this.freeze });
      return true;
    } catch {
      this.release();
      return false;
    }
  }

  private handle(msg: {
    type?: string;
    at?: number;
    kind?: Stallkind;
    since?: number;
    duration?: number;
    ctx?: Beatcontext;
  }): void {
    if (!msg || !this.running) return;
    if (msg.type === "ping") {
      this.worker?.postMessage({ type: "pong", at: msg.at });
      return;
    }
    const ctx = msg.ctx ?? this.ctx;
    if (msg.type === "stall" && msg.kind && typeof msg.duration === "number") {
      const report = buildreport(msg.kind, msg.since ?? Date.now() - msg.duration, msg.duration, true, ctx);
      this.options.onstall?.(report);
      return;
    }
    if (msg.type === "recover" && msg.kind && typeof msg.duration === "number") {
      const report = buildreport(msg.kind, msg.since ?? Date.now() - msg.duration, msg.duration, false, ctx);
      this.options.onrecover?.(report);
    }
  }

  private degrade(): void {
    this.release();
    if (this.running) this.fallback();
  }

  private fallback(): void {
    if (this.timer) return;
    this.last = Date.now();
    this.timer = setInterval(() => {
      const now = Date.now();
      const gap = now - this.last;
      const prev = this.last;
      this.last = now;
      const kind = classify(gap, this.jank, this.freeze);
      if (!kind) return;
      const report = buildreport(kind, prev, gap, false, this.ctx);
      this.options.onrecover?.(report);
    }, this.interval);
  }

  private release(): void {
    const worker = this.worker;
    this.worker = undefined;
    try {
      worker?.postMessage({ type: "stop" });
      worker?.terminate();
    } catch {
      void 0;
    }
    if (this.url && typeof URL !== "undefined" && typeof URL.revokeObjectURL === "function") {
      try {
        URL.revokeObjectURL(this.url);
      } catch {
        void 0;
      }
      this.url = undefined;
    }
  }

  stop(): void {
    this.running = false;
    this.release();
    if (this.timer) {
      clearInterval(this.timer);
      this.timer = undefined;
    }
  }
}
