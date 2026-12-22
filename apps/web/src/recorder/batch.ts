import { EventStream, type Envelope } from "@workshop/client";
import type { Recorder } from "./index";

export interface Batchstats {
  count: number;
  elapsed: number;
  bytes: number;
  parsems: number;
}

export interface Batchoptions {
  apply: (events: Envelope[]) => number | void;
  onflush?: (count: number, duration: number, stats: Batchstats) => void;
  delay?: number;
}

export interface Streamhandle {
  batch: Batcher;
  stream: EventStream;
  resync: (seq: number) => void;
  close: () => void;
}

export function attachstream(
  base: string,
  since: number,
  status: (online: boolean) => void,
  apply: (events: Envelope[]) => void,
  recorder: () => Recorder | null,
): Streamhandle {
  const batch = new Batcher({
    delay: 40,
    apply,
    onflush: (count, elapsed, stats) => {
      if (elapsed < 8 && count < 20 && stats.bytes < 16384) return;
      recorder()?.record("snapshot_apply", {
        "duration_ms": Math.round(elapsed),
        count,
        bytes: stats.bytes,
        detail: `parse_ms=${Math.round(stats.parsems * 10) / 10}`,
      });
    },
  });
  const onburst = (count: number, window: number, bytes: number, parsems: number) =>
    recorder()?.record("sse_burst", { count, "duration_ms": window, bytes, detail: `parse_ms=${parsems}` });
  const stream = new EventStream(base, since, "ws", status, {
    jitter: Math.random,
    hooks: {
      ondisconnect: (attempt, delay) => recorder()?.record("sse_disconnect", { count: attempt, "duration_ms": delay }),
      onreconnect: (attempt) => recorder()?.record("sse_reconnect", { count: attempt }),
      onerror: (attempt) => recorder()?.record("sse_error", { count: attempt }),
      onburst,
    },
  });
  stream.subscribe((event, bytes, parsems) => batch.push(event, bytes, parsems));
  return {
    batch,
    stream,
    resync: (seq: number) => {
      batch.clear();
      stream.reset(seq, true);
    },
    close: () => {
      batch.clear();
      stream.close();
    },
  };
}

export class Batcher {
  private queue: Envelope[] = [];
  private bytes = 0;
  private parsems = 0;
  private raf?: number;
  private timer?: ReturnType<typeof setTimeout>;
  private readonly delay: number;
  private readonly options: Batchoptions;

  constructor(options: Batchoptions) {
    this.options = options;
    this.delay = options.delay ?? 40;
  }

  pending(): number {
    return this.queue.length;
  }

  push(event: Envelope, bytes = 0, parsems = 0): void {
    this.queue.push(event);
    this.bytes += bytes;
    this.parsems += parsems;
    this.arm();
  }

  flush(): number {
    this.cancel();
    if (!this.queue.length) return 0;
    const items = this.queue;
    const bytes = this.bytes;
    const parsems = this.parsems;
    this.queue = [];
    this.bytes = 0;
    this.parsems = 0;
    const start = nowms();
    this.options.apply(items);
    const elapsed = Math.max(0, nowms() - start);
    this.options.onflush?.(items.length, elapsed, { count: items.length, elapsed, bytes, parsems });
    return items.length;
  }

  clear(): void {
    this.cancel();
    this.queue = [];
    this.bytes = 0;
    this.parsems = 0;
  }

  private arm(): void {
    if (this.raf !== undefined || this.timer !== undefined) return;
    this.timer = setTimeout(() => {
      this.timer = undefined;
      this.commit();
    }, this.delay);
  }

  private commit(): void {
    const visible = typeof globalThis.document === "undefined" || globalThis.document.visibilityState !== "hidden";
    if (!visible || typeof globalThis.requestAnimationFrame !== "function") {
      this.flush();
      return;
    }
    this.raf = globalThis.requestAnimationFrame(() => {
      this.raf = undefined;
      this.flush();
    });
  }

  private cancel(): void {
    if (this.raf !== undefined && typeof globalThis.cancelAnimationFrame === "function") {
      globalThis.cancelAnimationFrame(this.raf);
      this.raf = undefined;
    }
    if (this.timer !== undefined) {
      clearTimeout(this.timer);
      this.timer = undefined;
    }
  }
}

function nowms(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
}
