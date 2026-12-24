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

export function admittedcount(funnel: Channelfunnel) {
  return funnel.admitted ?? funnel.woke_turns;
}

export function filteredcount(funnel: Channelfunnel) {
  return funnel.filtered ?? funnel.quarantined + funnel.handled_zero_token + funnel.alert_folded;
}

export function droppedcount(funnel: Channelfunnel) {
  return funnel.dropped ?? funnel.quota_shed + funnel.breaker_blocked;
}

export function summaryadmitted(summary: Channelsummary) {
  return summary.admitted ?? summary.woke_turns;
}

export function summaryfiltered(summary: Channelsummary) {
  return summary.filtered ?? summary.quarantined + summary.handled_zero_token + summary.alert_folded;
}

export function summarydropped(summary: Channelsummary) {
  return summary.dropped ?? summary.quota_shed + summary.breaker_blocked;
}

export function droptone(count: number): Channeltone {
  return count > 0 ? "danger" : "neutral";
}

export function messageapplied(summary: Channelsummary) {
  return summary.message_deliveries_applied ?? summary.deliveries_applied;
}

export function messagepending(summary: Channelsummary) {
  return summary.message_deliveries_pending ?? summary.deliveries_pending;
}

export function messagefailed(summary: Channelsummary) {
  return summary.message_deliveries_failed ?? summary.deliveries_failed;
}

export function messageunknown(summary: Channelsummary) {
  return summary.message_deliveries_unknown ?? summary.deliveries_unknown;
}

export function ephemeralapplied(summary: Channelsummary) {
  return summary.ephemeral_deliveries_applied ?? 0;
}

export function billabletokens(summary: Channelsummary) {
  return summary.attributed_billable_tokens ?? summary.attributed_tokens;
}

export function attributedturns(summary: Channelsummary) {
  return summary.attributed_turns ?? 0;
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
