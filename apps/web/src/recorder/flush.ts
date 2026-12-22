import { diagnostics, type Diagbatch, type Diagreceipt } from "@workshop/client";
import type { Ring } from "./buffer";

export interface Flushcontext {
  base?: string;
  session: string;
  version?: string;
  boot?: string;
  web?: string;
  route?: string;
}

export interface Flushoptions {
  ring: Ring;
  context: () => Flushcontext;
  sender?: (base: string, batch: Diagbatch, keepalive: boolean) => Promise<Diagreceipt>;
  debounce?: number;
  interval?: number;
}

export class Flusher {
  private readonly ring: Ring;
  private readonly context: () => Flushcontext;
  private readonly sender: (base: string, batch: Diagbatch, keepalive: boolean) => Promise<Diagreceipt>;
  private readonly debounce: number;
  private readonly interval: number;
  private debouncetimer?: ReturnType<typeof setTimeout>;
  private periodtimer?: ReturnType<typeof setInterval>;
  private inflight?: Promise<boolean>;
  private failures = 0;
  private backoffuntil = 0;
  private running = false;

  constructor(options: Flushoptions) {
    this.ring = options.ring;
    this.context = options.context;
    this.sender = options.sender ?? ((base, batch, keepalive) => diagnostics(base, batch, { keepalive }));
    this.debounce = options.debounce ?? 1500;
    this.interval = options.interval ?? 30000;
  }

  start(): void {
    if (this.running) return;
    this.running = true;
    this.periodtimer = setInterval(() => {
      if (this.ring.size() > 0) void this.flush();
    }, this.interval);
  }

  stop(): void {
    this.running = false;
    if (this.debouncetimer) {
      clearTimeout(this.debouncetimer);
      this.debouncetimer = undefined;
    }
    if (this.periodtimer) {
      clearInterval(this.periodtimer);
      this.periodtimer = undefined;
    }
  }

  schedule(delay = this.debounce): void {
    if (!this.running || this.ring.size() === 0) return;
    if (this.debouncetimer) return;
    const wait = Math.max(delay, Math.max(0, this.backoffuntil - Date.now()));
    this.debouncetimer = setTimeout(() => {
      this.debouncetimer = undefined;
      void this.flush();
    }, wait);
  }

  flush(keepalive = false): Promise<boolean> {
    if (this.inflight) return this.inflight;
    if (!this.ring.size()) return Promise.resolve(true);
    if (!keepalive && Date.now() < this.backoffuntil) return Promise.resolve(false);
    const task = this.send(keepalive).finally(() => {
      if (this.inflight === task) this.inflight = undefined;
    });
    this.inflight = task;
    return task;
  }

  private async send(keepalive: boolean): Promise<boolean> {
    const entries = this.ring.peek(100);
    if (!entries.length) return true;
    const ctx = this.context();
    const batch: Diagbatch = {
      "session_id": ctx.session,
      "client_version": ctx.version,
      "boot_id": ctx.boot,
      "web_version": ctx.web,
      route: ctx.route,
      events: entries.map((row) => row.event),
    };
    const ids = entries.map((row) => row.id);
    try {
      await this.sender(ctx.base ?? "", batch, keepalive);
      this.ring.ack(ids);
      this.failures = 0;
      this.backoffuntil = 0;
      if (this.ring.size() > 0 && !keepalive) this.schedule(250);
      return true;
    } catch {
      const exp = Math.min(this.failures, 6);
      this.failures += 1;
      this.backoffuntil = Date.now() + Math.min(60000, 1000 * 2 ** exp);
      return false;
    }
  }
}
