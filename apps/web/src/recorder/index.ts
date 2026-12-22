import type { Diagevent, Diagkind, Snapshot } from "@workshop/client";
import { loadsession, Ring } from "./buffer";
import { Flusher } from "./flush";
import { attachprobes } from "./probes";
import { Heartbeat, type Stallreport } from "./worker";

export { attachstream, Batcher, type Streamhandle } from "./batch";
export { loadsession, maxbytes, maxentries, Ring, ringkey, sanitize, scrub, sessionkey } from "./buffer";
export { Flusher } from "./flush";
export { attachprobes } from "./probes";
export { classify, Heartbeat, type Stallreport } from "./worker";

export interface Recorderoptions {
  base?: string;
  version?: string;
  storage?: Storage;
  onpreload?: () => void;
  heartbeat?: boolean;
  probes?: boolean;
  autoflush?: boolean;
}

export class Recorder {
  readonly ring: Ring;
  readonly session: string;
  readonly flusher: Flusher;
  readonly beat: Heartbeat;
  private detach?: () => void;
  private running = false;
  private base: string;
  private version?: string;
  private currentroute = "";
  private boot?: string;
  private web?: string;
  private readonly options: Recorderoptions;

  constructor(options: Recorderoptions = {}) {
    this.options = options;
    this.base = options.base ?? "";
    this.version = options.version;
    this.ring = new Ring(options.storage);
    this.session = loadsession();
    this.flusher = new Flusher({
      ring: this.ring,
      context: () => ({
        base: this.base,
        session: this.session,
        version: this.version,
        boot: this.boot,
        web: this.web,
        route: this.currentroute || undefined,
      }),
    });
    this.beat = new Heartbeat({
      onstall: (report) => this.stall(report),
      onrecover: (report) => this.recover(report),
    });
  }

  start(): void {
    if (this.running) return;
    this.running = true;
    this.reclaim();
    if (this.options.probes !== false) {
      this.detach = attachprobes({
        emit: (kind, fields) => this.record(kind, fields),
        onpreload: () => this.options.onpreload?.(),
        onhide: () => void this.flush(true),
      });
    }
    if (this.options.heartbeat !== false) this.beat.start();
    if (this.options.autoflush !== false) {
      this.flusher.start();
      if (this.ring.size() > 0) void this.flusher.flush();
    }
  }

  stop(): void {
    this.running = false;
    this.detach?.();
    this.detach = undefined;
    this.beat.stop();
    this.flusher.stop();
  }

  context(next: { base?: string; boot?: string; web?: string; route?: string; version?: string }): void {
    let changed = false;
    if (next.base !== undefined) this.base = next.base;
    if (next.version !== undefined) this.version = next.version;
    if (next.boot !== undefined && next.boot !== this.boot) {
      this.boot = next.boot;
      changed = true;
    }
    if (next.web !== undefined && next.web !== this.web) {
      this.web = next.web;
      changed = true;
    }
    if (next.route !== undefined && next.route !== this.currentroute) {
      this.currentroute = next.route;
      changed = true;
      this.record("breadcrumb", { route: next.route, detail: `route:${next.route}` });
    }
    if (!changed) return;
    this.beat.sync({ route: this.currentroute || undefined, boot: this.boot, web: this.web });
    this.ring.checkpoint({
      at: new Date().toISOString(),
      route: this.currentroute || undefined,
      "boot_id": this.boot,
      "web_version": this.web,
      stalled: false,
    });
  }

  record(kind: Diagkind, fields: Partial<Diagevent> = {}): void {
    this.ring.push(kind, {
      route: this.currentroute || undefined,
      "boot_id": this.boot,
      "web_version": this.web,
      ...fields,
    });
    if (kind === "jank" || kind === "freeze" || kind === "boot_change" || kind === "web_change" || kind === "reload") {
      this.flusher.schedule(400);
      return;
    }
    this.flusher.schedule();
  }

  flush(keepalive = false): Promise<boolean> {
    return this.flusher.flush(keepalive);
  }

  private reclaim(): void {
    const prev = this.ring.take();
    if (!prev) return;
    this.record("freeze", {
      at: prev.since ?? prev.at,
      "duration_ms": prev["duration_ms"] ?? 2000,
      route: prev.route,
      "boot_id": prev["boot_id"],
      "web_version": prev["web_version"],
      detail: "recovered_after_reload",
    });
  }

  private stall(report: Stallreport): void {
    this.ring.checkpoint({
      at: new Date().toISOString(),
      route: report.route ?? (this.currentroute || undefined),
      "boot_id": report.boot ?? this.boot,
      "web_version": report.web ?? this.web,
      stalled: true,
      since: report.started,
      "duration_ms": report.duration,
    });
  }

  private recover(report: Stallreport): void {
    this.ring.checkpoint({
      at: new Date().toISOString(),
      route: report.route ?? (this.currentroute || undefined),
      "boot_id": report.boot ?? this.boot,
      "web_version": report.web ?? this.web,
      stalled: false,
    });
    this.record(report.kind, {
      at: report.started,
      "duration_ms": report.duration,
      route: report.route,
      "boot_id": report.boot,
      "web_version": report.web,
      detail: `${report.kind}_recovered`,
    });
  }
}

export function estimatesize(data: Snapshot): number {
  let total = data.groups.length * 160 + data.agents.length * 180 + data.tasks.length * 200;
  for (const post of data.posts) total += 120 + (post.body?.length ?? 0);
  for (const turn of data.history) total += 180 + (turn.prompt?.length ?? 0) + (turn.output?.length ?? 0);
  for (const mat of data.materials) total += 120 + (mat.content?.length ?? 0);
  return total;
}

let active: Recorder | null = null;

export function getrecorder(): Recorder | null {
  return active;
}

export function setrecorder(instance: Recorder | null): void {
  active = instance;
}

export function initrecorder(options: Recorderoptions = {}): Recorder {
  if (active) return active;
  const instance = new Recorder(options);
  active = instance;
  instance.start();
  return instance;
}
