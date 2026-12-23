import type { Channellivestatus, Channelthread, Channelthreaditem, Json } from "@workshop/client";

export interface Livebadge {
  text: string;
  eta: string | null;
  updated: string | null;
}

type Livesource = Pick<Channelthread, "active_live_stage" | "live_status" | "last_at"> &
  Pick<Channelthreaditem, "active_live_status" | "at" | "created_at">;

type Rulesource = Pick<Channelthreaditem, "detail_json" | "detail" | "raw_payload_json">;

const rulepattern = /^[a-z0-9_.:-]{1,64}$/i;

function picktext(status?: Channellivestatus | null): string {
  return (status?.label ?? status?.stage ?? "").trim();
}

function picketa(status?: Channellivestatus | null): string | null {
  const value = (status?.eta ?? "").trim();
  return value || null;
}

export function livestatus(source: Livesource): Livebadge | null {
  const primary = source.live_status;
  if (primary?.closed === true) return null;
  const legacy = source.active_live_status;
  if (legacy?.closed === true) return null;
  const text = picktext(primary) || picktext(legacy) || (source.active_live_stage ?? "").trim();
  if (!text) return null;
  const eta = picketa(primary) ?? picketa(legacy);
  const updated = primary?.updated_at ?? legacy?.updated_at ?? source.at ?? source.created_at ?? source.last_at ?? null;
  return { text, eta, updated };
}

export function elapsed(iso?: string | null, now = Date.now()): string {
  if (!iso) return "";
  const parsed = Date.parse(iso);
  if (!Number.isFinite(parsed)) return "";
  const secs = Math.floor((now - parsed) / 1000);
  if (secs < 0) return "";
  if (secs < 60) return `${secs}s`;
  if (secs < 3600) return `${Math.floor(secs / 60)}m`;
  const hours = Math.floor(secs / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  return mins > 0 ? `${hours}h ${mins}m` : `${hours}h`;
}

export function livelabel(badge: Livebadge, now = Date.now()): string {
  const parts = [badge.text];
  if (badge.eta) parts.push(`ETA ${badge.eta}`);
  const age = elapsed(badge.updated, now);
  if (age) parts.push(age);
  return parts.join(" · ");
}

function parseobject(raw?: string | Json | null): Record<string, unknown> | null {
  if (!raw) return null;
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    try {
      const value: unknown = JSON.parse(trimmed);
      if (value && typeof value === "object" && !Array.isArray(value)) {
        return value as Record<string, unknown>;
      }
      return null;
    } catch {
      return null;
    }
  }
  if (typeof raw === "object" && !Array.isArray(raw)) {
    return raw as Record<string, unknown>;
  }
  return null;
}

export function securityrule(source: Rulesource): string | null {
  const candidates = [source.detail_json, source.detail, source.raw_payload_json];
  for (const candidate of candidates) {
    const parsed = parseobject(candidate);
    const rule = parsed?.rule;
    if (typeof rule !== "string") continue;
    const trimmed = rule.trim();
    if (trimmed && rulepattern.test(trimmed)) return trimmed;
  }
  return null;
}
