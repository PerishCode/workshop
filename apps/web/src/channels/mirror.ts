import type {
  Channeldispatchref,
  Channelrule,
  Channelsecurityevent,
  Channelthread,
  Channelthreaditem,
  Group,
  Json,
} from "@workshop/client";
import type { Channeltone } from "./metrics";
import { actorkind, isuserthread } from "./pane/status";
export { demothread, demothreads } from "./demo";

export type Threadfilter = "all" | "user" | "risk" | "muted" | "blocked";
export type Viewmode = "rendered" | "raw";

export interface Rawview {
  text: string;
  parsed: boolean;
  truncated: boolean;
}

export interface Foldedentry {
  key: string;
  item: Channelthreaditem;
  history: Channelthreaditem[];
  stages: number;
}

export interface Envelopeentry {
  label: string;
  value: string;
}

export function dedupe<T extends { id: string }>(left: T[], right: T[]): T[] {
  const seen = new Set<string>();
  const out: T[] = [];
  for (const row of [...left, ...right]) {
    if (seen.has(row.id)) continue;
    seen.add(row.id);
    out.push(row);
  }
  return out;
}

export const filteroptions: Array<{ label: string; value: Threadfilter }> = [
  { label: "All", value: "all" },
  { label: "User", value: "user" },
  { label: "Risk & Blocked", value: "risk" },
  { label: "Quarantined / Muted", value: "muted" },
  { label: "Blocked", value: "blocked" },
];

export const modeoptions: Array<{ label: string; value: Viewmode }> = [
  { label: "Rendered", value: "rendered" },
  { label: "Raw", value: "raw" },
];

export function severityrank(value?: string | null): number {
  const lower = (value ?? "").toLowerCase();
  if (lower === "red" || lower === "high" || lower === "critical" || lower === "danger") return 3;
  if (lower === "yellow" || lower === "medium" || lower === "warn" || lower === "warning") return 2;
  if (lower === "info" || lower === "low") return 1;
  return 0;
}

export function severitytone(value?: string | null): Channeltone {
  const rank = severityrank(value);
  if (rank >= 3) return "danger";
  if (rank === 2) return "warn";
  if (rank === 1) return "accent";
  return "neutral";
}

export function flagtone(flag: string): Channeltone {
  const lower = flag.toLowerCase();
  if (lower.startsWith("red:") || lower.startsWith("danger:")) return "danger";
  if (lower.startsWith("yellow:") || lower.startsWith("warn:")) return "warn";
  return "accent";
}

export function threadtitle(thread: Channelthread): string {
  return (
    thread.display_name?.trim() ||
    (thread.chat_type === "p2p" ? thread.peer_name?.trim() : thread.chat_name?.trim()) ||
    thread.chat_name?.trim() ||
    thread.peer_name?.trim() ||
    thread.chat_id
  );
}

export function threadsubtitle(thread: Channelthread): string {
  return thread.peer_profile?.handle?.trim() || thread.peer_name?.trim() || "Conversation";
}

export const noisytags = new Set([
  "inbound",
  "outbound",
  "woke",
  "sent",
  "applied",
  "delivered",
  "text",
  "post",
  "interactive",
  "source",
  "payload_kind",
]);

export const abnormaldispositions = new Set(["quarantined", "blocked", "failed", "rejected", "error", "suppressed"]);

export function isnoisytag(value?: string | null): boolean {
  const clean = value?.trim().toLowerCase() ?? "";
  return !clean || noisytags.has(clean);
}

export function highsignalflags(flags?: string[]): string[] {
  return (flags ?? []).filter((flag) => !isnoisytag(flag));
}

export function abnormaldisposition(item: Pick<Channelthreaditem, "disposition" | "status">): string | null {
  const raw = (item.disposition ?? item.status ?? "").trim();
  if (!raw || isnoisytag(raw)) return null;
  return abnormaldispositions.has(raw.toLowerCase()) ? raw : null;
}

export function threadicon(thread: Channelthread): "formation" | "seat" {
  const kind = thread.chat_type?.trim().toLowerCase();
  if (kind === "group") return "formation";
  if (kind === "p2p" || thread.chat_id.toLowerCase().startsWith("p2p:")) return "seat";
  return thread.chat_name?.trim() && !thread.peer_name?.trim() ? "formation" : "seat";
}

export function threadmatches(thread: Channelthread, query: string, tag?: string): boolean {
  const needle = query.trim().replace(/^#+/, "").toLowerCase();
  const tagneedle = tag?.trim().replace(/^#+/, "").toLowerCase() ?? "";
  const tags = thread.tags ?? [];
  if (tagneedle && !tags.some((value) => value.trim().replace(/^#+/, "").toLowerCase() === tagneedle)) return false;
  if (!needle) return true;
  return [
    thread.display_name,
    thread.chat_name,
    thread.peer_name,
    thread.peer_profile?.handle,
    ...(thread.peer_profile?.domains ?? []),
    ...tags,
  ]
    .filter(Boolean)
    .some((value) => value!.toLowerCase().includes(needle));
}

export function senderlabel(item: Channelthreaditem): string {
  const named = item.sender_name?.trim() || item.sender?.trim();
  if (named) return named;
  const id = item.sender_id?.trim();
  if (!id || id.startsWith("ou_")) return "Collaborator";
  return id;
}

export function isriskthread(thread: Channelthread): boolean {
  return (
    severityrank(thread.max_risk_severity) >= 2 ||
    (thread.risk_count ?? 0) > 0 ||
    (thread.security_event_count ?? 0) > 0
  );
}

export function ismutedthread(thread: Channelthread): boolean {
  return Boolean(thread.muted || thread.quarantined);
}

export function isblockedthread(thread: Channelthread): boolean {
  return (thread.security_event_count ?? 0) > 0;
}

export function sortthreads(threads: Channelthread[]): Channelthread[] {
  return [...threads].sort((left, right) => {
    const a = left.last_at ?? "";
    const b = right.last_at ?? "";
    if (a !== b) return b.localeCompare(a);
    return left.chat_id.localeCompare(right.chat_id);
  });
}

export function filterthreads(
  threads: Channelthread[],
  filter: Threadfilter,
  userchats?: ReadonlySet<string>,
  query = "",
  tag?: string,
): Channelthread[] {
  const sorted = sortthreads(threads);
  let filtered = sorted;
  if (filter === "user") filtered = sorted.filter((thread) => isuserthread(thread, userchats));
  if (filter === "risk") filtered = sorted.filter(isriskthread);
  if (filter === "muted") filtered = sorted.filter(ismutedthread);
  if (filter === "blocked") filtered = sorted.filter(isblockedthread);
  return filtered.filter((thread) => threadmatches(thread, query, tag));
}

export function filtercounts(threads: Channelthread[], userchats?: ReadonlySet<string>): Record<Threadfilter, number> {
  return {
    all: threads.length,
    user: threads.filter((thread) => isuserthread(thread, userchats)).length,
    risk: threads.filter(isriskthread).length,
    muted: threads.filter(ismutedthread).length,
    blocked: threads.filter(isblockedthread).length,
  };
}

export function mergethreads(existing: Channelthread[], incoming: Channelthread[]): Channelthread[] {
  const map = new Map<string, Channelthread>();
  for (const row of existing) map.set(`${row.chat_id}::${row.thread_id ?? ""}`, row);
  for (const row of incoming) map.set(`${row.chat_id}::${row.thread_id ?? ""}`, row);
  return sortthreads([...map.values()]);
}

export function prettyraw(raw?: string | Json | null, truncated = false): Rawview {
  if (raw === null || raw === undefined || raw === "") {
    return { text: "No raw payload recorded.", parsed: false, truncated };
  }
  if (typeof raw !== "string") {
    return { text: JSON.stringify(raw, null, 2), parsed: true, truncated };
  }
  const trimmed = raw.trim();
  if (!trimmed) {
    return { text: "No raw payload recorded.", parsed: false, truncated };
  }
  try {
    return { text: JSON.stringify(JSON.parse(trimmed), null, 2), parsed: true, truncated };
  } catch {
    return { text: raw, parsed: false, truncated };
  }
}

export function itemraw(item: Channelthreaditem): Rawview {
  const source = item.kind === "outbound" ? (item.raw_outbound_json ?? item.raw_payload_json) : item.raw_payload_json;
  return prettyraw(source, Boolean(item.raw_truncated));
}

export function itemtime(item: Channelthreaditem): string {
  return item.at ?? item.created_at ?? "";
}

export function itemtext(item: Channelthreaditem): string {
  const value = item.rendered_text ?? item.text ?? item.summary_text ?? item.summary ?? item.excerpt_redacted ?? "";
  return value.trim() || "No rendered text available. Switch to Raw to inspect the unmodified payload.";
}

function fromsecurity(event: Channelsecurityevent): Channelthreaditem {
  return {
    id: event.id,
    kind: "security",
    at: event.created_at,
    created_at: event.created_at,
    chat_id: event.chat_id,
    thread_id: event.thread_id,
    anchor_key: event.anchor_key,
    sender_id: event.sender_id,
    actor_agent_id: event.actor_agent_id,
    severity: event.severity,
    event_kind: event.event_kind ?? event.kind ?? "security_event",
    code: event.code ?? event.rule_id ?? null,
    rule_id: event.rule_id ?? null,
    summary: event.summary ?? event.excerpt_redacted ?? "Security event recorded",
    excerpt_redacted: event.excerpt_redacted ?? null,
    raw_payload_json: event.detail_json ?? event.detail ?? null,
    risk_flags: event.risk_flags,
    source_ref: event.source_ref ?? event.rule_id ?? null,
    source_ingress_id: event.ingress_id ?? null,
  };
}

function patchgroup(item: Channelthreaditem): string | null {
  if (item.kind !== "outbound") return null;
  const external = (item.external_id ?? item.external_message_id ?? "").trim();
  if (external) return external;
  if (item.payload_kind === "patch_card") return `patch:${item.id}`;
  return null;
}

export function foldtimeline(
  items: Channelthreaditem[],
  events: Channelsecurityevent[] = [],
  dispatches: Channeldispatchref[] = [],
  showephemeral = false,
): Foldedentry[] {
  const visible = showephemeral ? items : items.filter((item) => item.delivery_kind !== "ephemeral_status");
  const seen = new Set(visible.map((item) => item.id));
  const byingress = new Map<string, Channeldispatchref>();
  for (const ref of dispatches) {
    if (ref.source_ingress_id) byingress.set(ref.source_ingress_id, ref);
  }
  const combined = [...visible];
  for (const event of events) {
    if (!seen.has(event.id)) {
      seen.add(event.id);
      combined.push(fromsecurity(event));
    }
  }
  const enriched = combined
    .map((item) => {
      const ref =
        byingress.get(item.id) ?? (item.source_ingress_id ? byingress.get(item.source_ingress_id) : undefined);
      if (!ref || item.dispatch_group_id) return item;
      const title = ref.target_group_title ?? ref.summary ?? undefined;
      return { ...item, dispatch_group_id: ref.target_group_id, dispatch_group_title: title };
    })
    .sort((left, right) => itemtime(left).localeCompare(itemtime(right)));

  const out: Foldedentry[] = [];
  const slots = new Map<string, number>();
  for (const item of enriched) {
    const group = patchgroup(item);
    if (group && slots.has(group)) {
      const index = slots.get(group)!;
      const current = out[index];
      const history = [...current.history, item];
      out[index] = { key: current.key, item, history, stages: history.length };
      continue;
    }
    const prev = out.at(-1);
    const foldprev =
      item.kind === "outbound" &&
      item.payload_kind === "patch_card" &&
      prev?.item.kind === "outbound" &&
      prev.item.source === item.source &&
      !group;
    if (foldprev && prev) {
      const history = [...prev.history, item];
      out[out.length - 1] = { key: prev.key, item, history, stages: history.length };
      continue;
    }
    const index = out.length;
    if (group) slots.set(group, index);
    out.push({ key: item.id, item, history: [item], stages: 1 });
  }
  return out;
}

export function findmuterule(rules: Channelrule[], chatid: string): Channelrule | undefined {
  return rules.find((rule) => rule.enabled && rule.chat_id === chatid && rule.action.type === "drop_silent");
}

export function grouplabel(groupid: string, title: string | null | undefined, groups: Group[]): string {
  if (title?.trim()) return title.trim();
  const match = groups.find((group) => group.id === groupid);
  return match?.title ?? groupid;
}

export function rawenvelope(item: Channelthreaditem): Envelopeentry[] {
  const rows: Array<[string, string | null | undefined]> = [
    ["ID", item.id],
    ["Kind", item.kind],
    ["Source", item.source],
    ["Chat ID", item.chat_id],
    ["Thread ID", item.thread_id],
    ["Anchor", item.anchor_key],
    ["External ID", item.external_id ?? item.external_message_id],
    ["Sender ID", item.sender_id],
    ["Sender Name", item.sender_name],
    ["Actor Agent", item.actor_agent_id],
    ["Actor Kind", item.kind === "outbound" ? actorkind(item) : item.actor_kind],
    ["Delegated By", item.delegated_by],
    ["Message Type", item.msg_type],
    ["Payload Kind", item.payload_kind],
    ["Disposition", item.disposition],
    ["Status", item.status],
    ["Template", item.template_name],
    ["Severity", item.severity],
    ["Event Kind", item.event_kind],
    ["Code / Rule", item.code ?? item.rule_id],
    ["Source Ref", item.source_ref],
    ["Dispatch Group", item.dispatch_group_id],
    ["Source Ingress", item.source_ingress_id],
    ["Created At", itemtime(item)],
  ];
  return rows
    .filter((entry): entry is [string, string] => Boolean(entry[1]))
    .map(([label, value]) => ({ label, value }));
}

export function mergeitems(
  existing: Channelthreaditem[],
  incoming: Channelthreaditem[],
  prepend = false,
): Channelthreaditem[] {
  const map = new Map<string, Channelthreaditem>();
  const ordered = prepend ? [...incoming, ...existing] : [...existing, ...incoming];
  for (const item of ordered) map.set(item.id, item);
  return [...map.values()].sort((left, right) => itemtime(left).localeCompare(itemtime(right)));
}
