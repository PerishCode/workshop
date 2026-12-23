import type {
  Actorkind,
  Channellivestatus,
  Channelthread,
  Channelthreaditem,
  Json,
  Personprofile,
  Sealedsecret,
} from "@workshop/client";

export const nondelegablecode = "user_identity_write_non_delegable";

export function actorkind(item: Pick<Channelthreaditem, "actor_kind">): Actorkind {
  return item.actor_kind === "user" ? "user" : "bot";
}

export function delegatedby(item: Pick<Channelthreaditem, "delegated_by">): string | null {
  const value = item.delegated_by?.trim();
  return value || null;
}

export function isuserthread(thread: Channelthread, userchats?: ReadonlySet<string>): boolean {
  return (
    Boolean(thread.has_user_actor) || (thread.user_actor_count ?? 0) > 0 || Boolean(userchats?.has(thread.chat_id))
  );
}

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

export function profilepill(profile?: Personprofile | null): string | null {
  if (!profile) return null;
  const parts = [profile.role?.trim(), profile.pronoun?.trim()].filter((part): part is string => Boolean(part));
  return parts.length ? parts.join(" · ") : null;
}

export function profiletitle(profile?: Personprofile | null): string | null {
  if (!profile) return null;
  const parts: string[] = [];
  const handle = profile.handle?.trim();
  if (handle) parts.push(handle.startsWith("@") ? handle : `@${handle}`);
  const domains = (profile.domains ?? []).map((item) => item.trim()).filter(Boolean);
  if (domains.length) parts.push(`domains: ${domains.join(", ")}`);
  const scope = profile.collaboration_scope?.trim();
  if (scope) parts.push(`scope: ${scope}`);
  return parts.length ? parts.join(" · ") : null;
}

export function secretexpiry(iso: string): string {
  const parsed = Date.parse(iso);
  if (!Number.isFinite(parsed)) return iso.trim() || "unknown";
  const date = new Date(parsed);
  const hours = String(date.getUTCHours()).padStart(2, "0");
  const mins = String(date.getUTCMinutes()).padStart(2, "0");
  return `${hours}:${mins}`;
}

export function secretlabel(badge: Sealedsecret): string {
  const tail = badge.burned ? "burned" : `expires ${secretexpiry(badge.expires_at)}`;
  return `SEALED ONE-TIME SECRET · ${badge.key} · sha256:${badge.sha256_prefix}… · ${tail}`;
}

export function secrettone(badge: Sealedsecret): "neutral" | "warn" {
  return badge.burned ? "neutral" : "warn";
}

export function secrettitle(badge: Sealedsecret): string {
  const state = badge.burned ? "burned" : `active until ${badge.expires_at}`;
  return `${badge.key} (sha256:${badge.sha256_prefix}) · ${state}`;
}

export function directionlabel(item: Channelthreaditem): string {
  if (item.kind === "inbound") return "Incoming";
  if (item.kind === "security") return "Safety alert";
  return actorkind(item) === "user" ? "User-Delegated Reply" : "Bot Reply";
}

export function outcomelabel(item: Channelthreaditem): string {
  if (item.kind === "security") {
    const rule = securityrule(item) ?? item.code ?? item.rule_id;
    return rule ? `Blocked by safety check (${rule})` : "Blocked by safety check";
  }
  const state = (item.disposition ?? item.status ?? "").trim().toLowerCase();
  if (state === "quarantined") return "Quarantined";
  if (state === "applied" || state === "sent" || state === "delivered") return "Delivered";
  if (state === "failed") return "Delivery failed";
  if (state === "unknown") return "Delivery status unknown";
  if (state === "pending" || state === "queued") return "Pending delivery";
  if (item.disposition || item.status) return item.disposition ?? item.status ?? "Recorded";
  return "Recorded";
}

export function outcometone(item: Channelthreaditem): "ok" | "warn" | "danger" | "neutral" {
  if (item.kind === "security") return "danger";
  const state = (item.disposition ?? item.status ?? "").trim().toLowerCase();
  if (state === "quarantined") return "warn";
  if (state === "failed" || state === "unknown") return "danger";
  if (state === "applied" || state === "sent" || state === "delivered") return "ok";
  return "neutral";
}
