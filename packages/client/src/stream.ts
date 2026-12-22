import type { Envelope } from "./types";

type Listener = (event: Envelope, bytes: number, parsems: number) => void;
type Transport = "ws" | "sse";

export interface Streamhooks {
  ondisconnect?: (attempt: number, delay: number) => void;
  onreconnect?: (attempt: number) => void;
  onerror?: (attempt: number) => void;
  onburst?: (count: number, window: number, bytes: number, parsems: number) => void;
}

export interface Streamoptions {
  jitter?: () => number;
  hooks?: Streamhooks;
  burstlimit?: number;
  burstwindow?: number;
}

function nowms(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
}

class Stream {
  private listeners = new Set<Listener>();
  private connection?: WebSocket | EventSource;
  private timer?: ReturnType<typeof setTimeout>;
  private failures = 0;
  private closed = false;
  private detached = false;
  private erred = false;
  private windowstart = 0;
  private windowcount = 0;
  private windowbytes = 0;
  private windowparse = 0;
  private peakreported = 0;

  constructor(
    readonly base = "",
    private since = 0,
    readonly transport: Transport = "ws",
    private status?: (online: boolean) => void,
    private options: Streamoptions = {},
  ) {}

  seq() {
    return this.since;
  }

  connected() {
    return Boolean(this.connection);
  }

  subscribe(listener: Listener) {
    this.closed = false;
    this.listeners.add(listener);
    if (!this.connection && !this.timer) this.connect();
    return () => {
      this.listeners.delete(listener);
      if (!this.listeners.size) this.close();
    };
  }

  reset(since: number, reopen = false) {
    this.since = Math.max(0, since);
    if (!reopen || this.closed || !this.listeners.size) return;
    clearTimeout(this.timer);
    this.timer = undefined;
    const channel = this.connection;
    this.connection = undefined;
    channel?.close();
    this.failures = 0;
    this.connect();
  }

  private connect() {
    if (this.closed || !this.listeners.size || this.connection) return;
    clearTimeout(this.timer);
    this.timer = undefined;
    this.erred = false;
    const socket = this.transport === "ws";
    const url = new URL("/api/v1/" + (socket ? "events" : "stream"), this.base || location.origin);
    url.searchParams.set("since_seq", String(this.since));
    if (socket) url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
    const channel = socket ? new WebSocket(url) : new EventSource(url, { withCredentials: true });
    this.connection = channel;
    channel.onopen = () => {
      if (channel !== this.connection) return;
      const attempt = this.failures;
      const recover = this.detached;
      this.failures = 0;
      this.detached = false;
      this.erred = false;
      if (recover) this.options.hooks?.onreconnect?.(attempt);
      this.status?.(true);
    };
    channel.onmessage = (frame: MessageEvent) => {
      if (channel !== this.connection) return;
      const raw = typeof frame.data === "string" ? frame.data : "";
      const bytes = raw.length;
      const start = nowms();
      let event: Envelope;
      try {
        event = JSON.parse(raw);
      } catch {
        return;
      }
      const parsems = Math.max(0, nowms() - start);
      if (!Number.isSafeInteger(event?.seq) || event.seq <= this.since || !event.payload?.type) return;
      this.since = event.seq;
      this.meter(bytes, parsems);
      for (const listener of this.listeners) listener(event, bytes, parsems);
    };
    channel.onerror = () => {
      if (channel !== this.connection) return;
      if (!this.erred) {
        this.erred = true;
        this.options.hooks?.onerror?.(this.failures + 1);
      }
      this.retry(channel);
    };
    if ("onclose" in channel) channel.onclose = () => this.retry(channel);
  }

  private flushburst(now: number) {
    const hook = this.options.hooks?.onburst;
    const limit = this.options.burstlimit ?? 40;
    if (!hook || this.windowcount < limit || this.windowcount === this.peakreported) return;
    this.peakreported = this.windowcount;
    hook(
      this.windowcount,
      Math.max(1, now - this.windowstart),
      this.windowbytes,
      Math.round(this.windowparse * 10) / 10,
    );
  }

  private meter(bytes: number, parsems: number) {
    const hook = this.options.hooks?.onburst;
    if (!hook) return;
    const span = this.options.burstwindow ?? 1000;
    const limit = this.options.burstlimit ?? 40;
    const now = Date.now();
    if (!this.windowstart || now - this.windowstart >= span) {
      if (this.windowstart) this.flushburst(now);
      this.windowstart = now;
      this.windowcount = 1;
      this.windowbytes = bytes;
      this.windowparse = parsems;
      this.peakreported = 0;
      if (this.windowcount >= limit) this.flushburst(now);
      return;
    }
    this.windowcount += 1;
    this.windowbytes += bytes;
    this.windowparse += parsems;
    if (this.windowcount === limit || (this.windowcount > limit && this.windowcount % limit === 0)) {
      this.flushburst(now);
    }
  }

  private retry(channel: WebSocket | EventSource) {
    if (channel !== this.connection) return;
    this.connection = undefined;
    channel.close();
    if (this.closed || !this.listeners.size) return;
    this.flushburst(Date.now());
    const attempt = this.failures + 1;
    const exp = Math.min(this.failures, 6);
    this.failures += 1;
    const raw = Math.min(30000, 500 * 2 ** exp);
    const jitter = this.options.jitter ? this.options.jitter() : 0;
    const delay = Math.min(30000, Math.round(raw * (1 + Math.max(0, Math.min(1, jitter)) * 0.3)));
    this.detached = true;
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.connect();
    }, delay);
    this.options.hooks?.ondisconnect?.(attempt, delay);
    this.status?.(false);
  }

  close() {
    this.closed = true;
    this.flushburst(Date.now());
    clearTimeout(this.timer);
    this.timer = undefined;
    const channel = this.connection;
    this.connection = undefined;
    channel?.close();
    this.listeners.clear();
  }
}

export { Stream as EventStream };
