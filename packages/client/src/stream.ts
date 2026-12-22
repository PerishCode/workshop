import type { Envelope } from "./types";

type Listener = (event: Envelope) => void;
type Transport = "ws" | "sse";

class Stream {
  private listeners = new Set<Listener>();
  private connection?: WebSocket | EventSource;
  private timer?: ReturnType<typeof setTimeout>;
  private failures = 0;

  constructor(
    readonly base = "",
    private since = 0,
    readonly transport: Transport = "ws",
    private status?: (online: boolean) => void,
  ) {}

  subscribe(listener: Listener) {
    this.listeners.add(listener);
    if (!this.connection && !this.timer) this.connect();
    return () => {
      this.listeners.delete(listener);
      if (!this.listeners.size) this.close();
    };
  }

  private connect() {
    const socket = this.transport === "ws";
    const url = new URL("/api/v1/" + (socket ? "events" : "stream"), this.base || location.origin);
    url.searchParams.set("since_seq", String(this.since));
    if (socket) url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
    const channel = socket ? new WebSocket(url) : new EventSource(url, { withCredentials: true });
    this.connection = channel;
    channel.onopen = () => {
      if (channel !== this.connection) return;
      this.failures = 0;
      this.status?.(true);
    };
    channel.onmessage = (frame: MessageEvent) => {
      if (channel !== this.connection) return;
      let event: Envelope;
      try {
        event = JSON.parse(frame.data);
      } catch {
        return;
      }
      if (!Number.isSafeInteger(event?.seq) || event.seq <= this.since || !event.payload?.type) return;
      this.since = event.seq;
      for (const listener of this.listeners) listener(event);
    };
    const retry = () => this.retry(channel);
    channel.onerror = retry;
    if ("onclose" in channel) channel.onclose = retry;
  }

  private retry(channel: WebSocket | EventSource) {
    if (channel !== this.connection) return;
    this.connection = undefined;
    channel.close();
    const delay = Math.min(30000, 500 * 2 ** this.failures++);
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.connect();
    }, delay);
    this.status?.(false);
  }

  close() {
    clearTimeout(this.timer);
    this.timer = undefined;
    const channel = this.connection;
    this.connection = undefined;
    channel?.close();
    this.listeners.clear();
  }
}

export { Stream as EventStream };
