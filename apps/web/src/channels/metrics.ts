import type {
  Channelfunnel,
  Channelmetric,
  Channelrule,
  Channelstatus,
  Channelsummary,
  Circuitmode,
} from "@workshop/client";
import type { Sign } from "@workshop/components";
import { formathash, parsehash, type Route } from "../lib/route";

export type Channeltone = "neutral" | "accent" | "ok" | "warn" | "danger";

export const circuitoptions: Array<{ label: string; value: Circuitmode }> = [
  { label: "Auto", value: "auto" },
  { label: "Open (Kill)", value: "open" },
  { label: "Closed", value: "closed" },
];

export function shieldedcount(
  funnel: Pick<Channelfunnel, "handled_zero_token" | "alert_folded" | "breaker_blocked" | "quota_shed" | "quarantined">,
) {
  return (
    funnel.handled_zero_token + funnel.alert_folded + funnel.breaker_blocked + funnel.quota_shed + funnel.quarantined
  );
}

export function offloadratio(funnel: Channelfunnel) {
  if (funnel.ingress_total <= 0) return 0;
  return Math.min(1, shieldedcount(funnel) / funnel.ingress_total);
}

export function summaryshielded(summary: Channelsummary) {
  return shieldedcount(summary);
}

export function summaryratio(summary: Channelsummary) {
  if (summary.ingress_total <= 0) return 0;
  return Math.min(1, summaryshielded(summary) / summary.ingress_total);
}

export function healthmark(status: Channelstatus, connected: boolean): Channeltone {
  if (status === "degraded") return "danger";
  if (status === "paused" || status === "connecting") return "warn";
  if (connected || status === "connected") return "ok";
  return "neutral";
}

export function healthlabel(status: Channelstatus, connected: boolean) {
  if (status === "paused") return "Paused";
  if (status === "degraded") return "Degraded";
  if (connected || status === "connected") return "Connected";
  if (status === "connecting") return "Connecting";
  if (status === "retired") return "Retired";
  return "Disconnected";
}

export function kindicon(kind: string): Sign {
  return kind.toLowerCase() === "feishu" ? "feishu" : "channel";
}

export function circuittone(mode: Circuitmode): Channeltone {
  if (mode === "open") return "danger";
  if (mode === "closed") return "warn";
  return "ok";
}

export function circuitlabel(mode: Circuitmode) {
  if (mode === "open") return "Open · Kill-Switch";
  if (mode === "closed") return "Closed · Bypass";
  return "Auto";
}

export function rulematch(rule: Channelrule) {
  const parts: string[] = [];
  if (rule.prefix) parts.push(`prefix "${rule.prefix}"`);
  if (rule.keyword) parts.push(`keyword "${rule.keyword}"`);
  if (rule.chat_type) parts.push(`chat ${rule.chat_type}`);
  if (rule.chat_id) parts.push(`room ${rule.chat_id}`);
  if (rule.sender_id) parts.push(`sender ${rule.sender_id}`);
  return parts.length ? parts.join(" · ") : "any message";
}

export function ruleaction(rule: Channelrule) {
  if (rule.action.type === "static_reply") {
    const preview = rule.action.text?.trim();
    return preview ? `Static reply: ${preview.slice(0, 32)}` : "Static reply (card)";
  }
  if (rule.action.type === "drop_silent") return "Drop silent";
  return "Pass to breaker";
}

export function isunavailable(error: unknown) {
  if (!error || typeof error !== "object") return false;
  if ("status" in error && (error as { status?: unknown }).status === 404) return true;
  if (error instanceof Error && /\b404\b/.test(error.message)) return true;
  return false;
}

export function recountsummary(summary: Channelsummary, channels: Channelmetric[]): Channelsummary {
  let connected = 0;
  let degraded = 0;
  let paused = 0;
  for (const row of channels) {
    if (row.connected || row.status === "connected") connected += 1;
    if (row.status === "degraded") degraded += 1;
    if (row.status === "paused") paused += 1;
  }
  return {
    ...summary,
    total_channels: channels.length,
    connected_channels: connected,
    degraded_channels: degraded,
    paused_channels: paused,
  };
}

export function readroute(raw = ""): Route {
  return parsehash(raw);
}

export function writeroute(route: Route) {
  return formathash(route);
}
