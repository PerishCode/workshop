import type { Diagevent, Diagkind } from "@workshop/client";

export const ringkey = "workshop.diag.ring";
export const sessionkey = "workshop.diag.session";
export const maxentries = 80;
export const maxbytes = 32768;

export interface Entry {
  id: number;
  event: Diagevent;
}

export interface Checkpoint {
  at: string;
  route?: string;
  "boot_id"?: string;
  "web_version"?: string;
  stalled: boolean;
  since?: string;
  "duration_ms"?: number;
}

interface Stored {
  seq: number;
  entries: Entry[];
  heartbeat?: Checkpoint;
}

const secretpair =
  /(authorization|cookie|set-cookie|password|passwd|secret|api[_-]?key|token)\s*[:=]\s*(?:bearer\s+)?[^\s;,&"'`]+/gi;
const bearer = /\bbearer\s+[a-z0-9._\-+/=]+/gi;
const longtoken = /\b(?:sk|pk|ghp|gho|xoxb|xoxp|eyJ)[a-z0-9._\-]{12,}/gi;
const hexrun = /\b[a-f0-9]{40,}\b/gi;

export function scrub(value: string | undefined, limit: number): string | undefined {
  if (value === undefined) return undefined;
  const cleaned = value
    .replace(secretpair, (match, key: string) => (match ? `${key}=[redacted]` : ""))
    .replace(bearer, "Bearer [redacted]")
    .replace(longtoken, "[redacted]")
    .replace(hexrun, "[redacted]")
    .replace(/\s+/g, " ")
    .trim();
  if (!cleaned) return undefined;
  return cleaned.length > limit ? cleaned.slice(0, limit) : cleaned;
}

export function sanitize(kind: Diagkind, raw: Partial<Diagevent> = {}): Diagevent {
  const event: Diagevent = {
    at: scrub(raw.at, 64) ?? new Date().toISOString(),
    kind,
  };
  if (typeof raw["duration_ms"] === "number" && Number.isFinite(raw["duration_ms"]) && raw["duration_ms"] >= 0) {
    event["duration_ms"] = Math.round(raw["duration_ms"]);
  }
  if (typeof raw.bytes === "number" && Number.isFinite(raw.bytes) && raw.bytes >= 0) {
    event.bytes = Math.round(raw.bytes);
  }
  if (typeof raw.count === "number" && Number.isFinite(raw.count) && raw.count >= 0) {
    event.count = Math.round(raw.count);
  }
  const route = scrub(raw.route, 256);
  const boot = scrub(raw["boot_id"], 64);
  const web = scrub(raw["web_version"], 64);
  const detail = scrub(raw.detail, 256);
  if (route) event.route = route;
  if (boot) event["boot_id"] = boot;
  if (web) event["web_version"] = web;
  if (detail) event.detail = detail;
  return event;
}

function readstore(storage: Storage | undefined, key: string): string | null {
  try {
    return storage?.getItem(key) ?? null;
  } catch {
    return null;
  }
}

function writestore(storage: Storage | undefined, key: string, value: string): boolean {
  try {
    storage?.setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

function makesession(): string {
  const rand = globalThis.crypto?.randomUUID?.();
  if (rand) return rand.slice(0, 64);
  return `s-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

export function loadsession(storage?: Storage): string {
  const store = storage ?? globalThis.sessionStorage;
  const existing = scrub(readstore(store, sessionkey) ?? undefined, 64);
  if (existing) return existing;
  const created = makesession();
  writestore(store, sessionkey, created);
  return created;
}

function bytesize(text: string): number {
  return typeof TextEncoder === "function" ? new TextEncoder().encode(text).length : text.length;
}

function parse(raw: string | null): Stored {
  if (!raw) return { seq: 0, entries: [] };
  try {
    const parsed = JSON.parse(raw) as Partial<Stored>;
    const entries = Array.isArray(parsed.entries)
      ? parsed.entries.filter((row): row is Entry => typeof row?.id === "number" && Boolean(row?.event?.kind))
      : [];
    const seq = typeof parsed.seq === "number" && Number.isFinite(parsed.seq) ? parsed.seq : 0;
    const heartbeat = parsed.heartbeat && typeof parsed.heartbeat.at === "string" ? parsed.heartbeat : undefined;
    return { seq, entries, heartbeat };
  } catch {
    return { seq: 0, entries: [] };
  }
}

export class Ring {
  private state: Stored;
  private readonly store?: Storage;
  private readonly limit: number;
  private readonly bytes: number;

  constructor(storage?: Storage, limit = maxentries, bytes = maxbytes) {
    this.store = storage ?? safe();
    this.limit = Math.max(1, limit);
    this.bytes = Math.max(256, bytes);
    this.state = parse(readstore(this.store, ringkey));
    this.trim();
  }

  push(kind: Diagkind, raw: Partial<Diagevent> = {}): Entry {
    const entry: Entry = {
      id: ++this.state.seq,
      event: sanitize(kind, raw),
    };
    this.state.entries.push(entry);
    this.trim();
    this.persist();
    return entry;
  }

  peek(count = 100): Entry[] {
    return this.state.entries.slice(0, Math.max(1, Math.min(100, count)));
  }

  size(): number {
    return this.state.entries.length;
  }

  ack(ids: number[]): number {
    if (!ids.length) return 0;
    const done = new Set(ids);
    const before = this.state.entries.length;
    this.state.entries = this.state.entries.filter((row) => !done.has(row.id));
    const removed = before - this.state.entries.length;
    if (removed > 0) this.persist();
    return removed;
  }

  checkpoint(next: Checkpoint): void {
    const raw = next["duration_ms"];
    const duration = typeof raw === "number" && Number.isFinite(raw) ? Math.round(raw) : undefined;
    this.state.heartbeat = {
      at: scrub(next.at, 64) ?? new Date().toISOString(),
      route: scrub(next.route, 256),
      "boot_id": scrub(next["boot_id"], 64),
      "web_version": scrub(next["web_version"], 64),
      stalled: Boolean(next.stalled),
      since: scrub(next.since, 64),
      "duration_ms": duration,
    };
    this.persist();
  }

  take(): Checkpoint | undefined {
    const current = this.state.heartbeat;
    if (!current || !current.stalled) return undefined;
    this.state.heartbeat = { ...current, stalled: false };
    this.persist();
    return current;
  }

  clear(): void {
    this.state.entries = [];
    this.state.heartbeat = undefined;
    this.persist();
  }

  private trim(): void {
    while (this.state.entries.length > this.limit) this.state.entries.shift();
    while (this.state.entries.length > 1 && bytesize(JSON.stringify(this.state)) > this.bytes) {
      this.state.entries.shift();
    }
    if (this.state.entries.length === 1 && bytesize(JSON.stringify(this.state)) > this.bytes) {
      const only = this.state.entries[0];
      if (only.event.detail) only.event.detail = only.event.detail.slice(0, 64);
    }
  }

  private persist(): void {
    const payload = JSON.stringify(this.state);
    if (writestore(this.store, ringkey, payload)) return;
    while (this.state.entries.length > 1) {
      this.state.entries.shift();
      if (writestore(this.store, ringkey, JSON.stringify(this.state))) return;
    }
  }
}

function safe(): Storage | undefined {
  try {
    return globalThis.localStorage;
  } catch {
    return undefined;
  }
}
