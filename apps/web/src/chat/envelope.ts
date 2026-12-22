import type { Agent, Group, Post } from "@workshop/client";
import type { Bubblechip, Sign } from "@workshop/components";

export type Envelopekind = "human" | "board" | "task" | "system" | "channel" | "agent";
export type Envelopetone = "ok" | "warn" | "accent" | "neutral";

export interface Envelopematerial {
  id: string;
  label: string;
}

export interface Unwrapped {
  body: string;
  author: string;
  icon: Sign;
  badge?: string;
  tone: Envelopetone;
  chips: Bubblechip[];
  materials: Envelopematerial[];
  interactionid?: string;
  seq?: number;
  kind: Envelopekind;
}

export interface Unwrapcontext {
  origin?: string;
  author?: string;
  source?: string | null;
  event?: string | null;
  groups?: Group[];
  agents?: Agent[];
  posts?: Post[];
  secretaryid?: string | null;
  group?: Group;
}

export const humanhandle = "hanyuanxi";
export function ishumanlabel(raw: string) {
  return /^(?:hanyuanxi(?:#human)?|operator|human|user)$/i.test(raw.trim().replace(/^@/, ""));
}
export function postauthor(row: Post, agents?: Agent[]) {
  const live = row.author_agent_id ? agents?.find((a) => a.id === row.author_agent_id)?.name : undefined;
  return live || (!row.author_agent_id && ishumanlabel(row.author_label) ? humanhandle : row.author_label);
}

interface Tagmatch {
  tag: string;
  attrs: Record<string, string>;
  inner: string;
  before: string;
  after: string;
}

interface Eventinfo {
  badge: string;
  tone: Envelopetone;
  icon: Sign;
  author?: string;
}

const attrpattern = /([a-zA-Z0-9_-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g;
const outerpattern = /<(workshop-(?:board-batch|board|system|task|channel))\b([^>]*)>([\s\S]*?)<\/\1>/i;
const boarditempattern = /<workshop-board\b([^>]*)>([\s\S]*?)<\/workshop-board>/gi;
const straypattern = /<\/?workshop-[a-z0-9-]+(?:\s[^>]*)?>/gi;
const legacyinboxpattern = /^\[Board Inbox(?:\s*·\s*[^\]]+)?\]\s*/i;
const legacyboardpattern = /^\[Board\s*#(\d+)(?:\s*·\s*([^\]]+))?\]\s*/i;
const legacymatpattern = /\[Materials:\s*([^\]]+)\]\s*/gi;
const clipattern = /(?:^|\s+)Inspect:\s*workshop\s+interact\s+(?:show|get)\s+([^\s;.,/]+)[^\n]*$/i;

const events: Record<string, Eventinfo> = {
  "interaction_pending": { badge: "Pending Decision", tone: "warn", icon: "decision", author: "System · Decision" },
  "interaction_resolved": { badge: "Decision Resolved", tone: "ok", icon: "decision" },
  "interaction_cancelled": { badge: "Decision Cancelled", tone: "neutral", icon: "decision" },
  "interaction_escalated": { badge: "Decision Escalated", tone: "warn", icon: "decision" },
  "interaction_expired": { badge: "Decision Expired", tone: "warn", icon: "timer" },
  "decision_alert": { badge: "Decision Alert", tone: "warn", icon: "alert" },
  "dispatch_ready": { badge: "Dispatch Ready", tone: "accent", icon: "task" },
  "scheduled_wake": { badge: "Scheduled Wake", tone: "neutral", icon: "timer", author: "System · Timer" },
  timer: { badge: "Scheduled Wake", tone: "neutral", icon: "timer", author: "System · Timer" },
  heartbeat: { badge: "Scheduled Wake", tone: "neutral", icon: "timer", author: "System · Timer" },
  "idle_hint": { badge: "Scheduled Wake", tone: "neutral", icon: "timer", author: "System · Timer" },
  "session_retired": { badge: "Session Retired", tone: "neutral", icon: "system" },
  "resume_fallback": { badge: "Resume Fallback", tone: "warn", icon: "system" },
};

const actions: Record<string, { badge: string; tone: Envelopetone }> = {
  assigned: { badge: "Task Assigned", tone: "accent" },
  submitted: { badge: "Task Submitted", tone: "accent" },
  verified: { badge: "Task Verified", tone: "ok" },
  settled: { badge: "Task Settled", tone: "ok" },
  rejected: { badge: "Task Rejected", tone: "warn" },
};

const entities: Record<string, string> = { "&quot;": '"', "&apos;": "'", "&lt;": "<", "&gt;": ">", "&amp;": "&" };

function unescape(raw: string) {
  return raw.replace(/&(?:quot|apos|lt|gt|amp);/g, (token) => entities[token] ?? token);
}

function parseattrs(raw: string) {
  const out: Record<string, string> = {};
  for (const match of raw.matchAll(attrpattern)) {
    out[match[1].toLowerCase()] = unescape(match[2] ?? match[3] ?? "").trim();
  }
  return out;
}

function parsematerials(raw: string): Envelopematerial[] {
  const items: Envelopematerial[] = [];
  for (const entry of raw.split(",")) {
    const clean = entry.trim();
    if (!clean) continue;
    const match = clean.match(/^([^\s(]+)\s*\(([^)]+)\)$/);
    items.push(match ? { id: match[1].trim(), label: match[2].trim() } : { id: clean, label: clean });
  }
  return items;
}

function extracttag(text: string): Tagmatch | null {
  const match = outerpattern.exec(text);
  if (!match) return null;
  return {
    tag: match[1].toLowerCase(),
    attrs: parseattrs(match[2] ?? ""),
    inner: match[3] ?? "",
    before: text.slice(0, match.index).trim(),
    after: text.slice(match.index + match[0].length).trim(),
  };
}

function shortid(id: string) {
  return id.length > 12 ? id.slice(0, 8) : id;
}

function stripcli(raw: string) {
  const text = raw.trim();
  const match = text.match(clipattern);
  if (!match) return { text, interactionid: undefined };
  return { text: text.replace(clipattern, "").trim(), interactionid: match[1]?.trim() || undefined };
}

function humanize(raw: string) {
  return raw
    .trim()
    .replace(/[_-]+/g, " ")
    .replace(/\s+/g, " ")
    .replace(/\b[a-z]/g, (ch) => ch.toUpperCase());
}

function eventmeta(event: string): Eventinfo {
  const lower = event.trim().toLowerCase();
  return events[lower] ?? { badge: humanize(lower), tone: "neutral", icon: "system" };
}

function taskbadge(action: string): { badge: string; tone: Envelopetone } {
  const lower = action.trim().toLowerCase();
  return (
    actions[lower] ??
    (lower ? { badge: "Task · " + humanize(lower), tone: "accent" } : { badge: "Task", tone: "accent" })
  );
}

function resolvegroup(groupid: string | undefined, ctx: Unwrapcontext) {
  return groupid ? ctx.groups?.find((row) => row.id === groupid) : undefined;
}

function formatgroup(target: Group, ctx: Unwrapcontext) {
  if (ctx.secretaryid && target.id === ctx.secretaryid) return target.title;
  return target.parent_group_id && target.id !== ctx.group?.id ? "Child · " + target.title : target.title;
}

function pushchip(chips: Bubblechip[], label: string, tone: Envelopetone = "neutral") {
  if (label && !chips.some((item) => item.label === label)) chips.push({ label, tone });
}

function pushmaterials(target: Envelopematerial[], incoming: Envelopematerial[]) {
  for (const item of incoming) {
    if (!target.some((row) => row.id === item.id)) target.push(item);
  }
}

function roleicon(author: string, kind: Envelopekind, ctx: Unwrapcontext): Sign {
  const lower = author.trim().toLowerCase();
  if (kind === "channel" || lower.startsWith("channel") || lower.includes("feishu")) return "feishu";
  if (kind === "task") return "task";
  if (ishumanlabel(lower)) return "operator";
  if (lower.includes("秘书处") || lower.includes("secretary")) return "secretary";
  if (lower.includes("timer")) return "timer";
  if (lower.includes("decision")) return "decision";
  if (lower === "system" || lower === "workshop" || lower.startsWith("system ·")) return "system";
  const matched = ctx.agents?.find((row) => row.name.toLowerCase() === lower);
  if (matched) {
    if (ctx.secretaryid && matched.group_id === ctx.secretaryid) return "secretary";
    return matched.tags.includes("system:leader") ? "leader" : "worker";
  }
  if (lower === "leader" || lower.endsWith("· leader")) return "leader";
  if (kind === "board") return "board";
  if (kind === "system") return "system";
  return kind === "agent" ? "worker" : "operator";
}

function parsesource(raw: string): { author?: string; seq?: number; event?: string; kind?: Envelopekind } {
  const clean = raw.trim();
  const board = clean.match(/^Board\s*#(\d+)(?:\s*·\s*(.+))?$/i);
  if (board) return { kind: "board", seq: Number(board[1]), author: board[2]?.trim() || undefined };
  const sys = clean.match(/^System\s*·\s*(.+)$/i);
  if (sys) return { kind: "system", author: "System", event: sys[1].trim() };
  const task = clean.match(/^Task\s*·\s*(.+)$/i);
  if (task) return { kind: "task", author: task[1].trim() };
  if (/^(?:Channel|Feishu)\s*·\s*(.+)$/i.test(clean)) return { kind: "channel", author: clean };
  return { author: clean || undefined };
}

function striplegacy(text: string) {
  let current = text.trim();
  let board = false;
  let seq: number | undefined;
  let author: string | undefined;
  const materials: Envelopematerial[] = [];
  if (legacyinboxpattern.test(current)) {
    board = true;
    current = current.replace(legacyinboxpattern, "").trim();
  }
  const match = current.match(legacyboardpattern);
  if (match) {
    board = true;
    seq = Number(match[1]);
    if (match[2]) author = match[2].trim();
    current = current.slice(match[0].length).trim();
  }
  current = current
    .replace(legacymatpattern, (token, list: string) => {
      pushmaterials(materials, parsematerials(list));
      return token ? "" : "";
    })
    .trim();
  return { text: current, seq, author, materials, board };
}

function stripstray(text: string) {
  return text
    .replace(straypattern, "")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

function unwrapbatch(inner: string, ctx: Unwrapcontext): Unwrapped {
  const matches = [...inner.matchAll(boarditempattern)];
  if (!matches.length) return unwrap(stripstray(inner), { ...ctx, origin: "board" });
  if (matches.length === 1) return unwrap(matches[0][0], ctx);
  const parts: string[] = [];
  const chips: Bubblechip[] = [];
  const materials: Envelopematerial[] = [];
  let interactionid: string | undefined;
  let firstauthor = "";
  for (const row of matches) {
    const parsed = unwrap(row[0], ctx);
    if (!firstauthor && parsed.author) firstauthor = parsed.author;
    const head = parsed.seq ? `**${parsed.author} · #${parsed.seq}**` : `**${parsed.author}**`;
    parts.push(parsed.body ? head + "\n\n" + parsed.body : head);
    for (const chip of parsed.chips) pushchip(chips, chip.label, chip.tone);
    pushmaterials(materials, parsed.materials);
    if (!interactionid && parsed.interactionid) interactionid = parsed.interactionid;
  }
  return {
    body: stripstray(parts.join("\n\n---\n\n")),
    author: firstauthor || "Board",
    icon: "board",
    badge: `Board Batch · ${matches.length}`,
    tone: "accent",
    chips,
    materials,
    interactionid,
    kind: "board",
  };
}

function applysystem(
  attrs: Record<string, string>,
  inner: string,
  ctx: Unwrapcontext,
  chips: Bubblechip[],
  materials: Envelopematerial[],
): Unwrapped {
  const nested = extracttag(inner) ? unwrap(inner, ctx) : null;
  const cleaned = stripcli(nested ? nested.body : unescape(inner));
  const event = attrs.event || ctx.event || "";
  const meta = event ? eventmeta(event) : { badge: "System", tone: "neutral" as Envelopetone, icon: "system" as Sign };
  const interactionid = attrs.interaction_id || cleaned.interactionid || nested?.interactionid;
  const target = resolvegroup(attrs.group_id, ctx);
  let author = target ? formatgroup(target, ctx) : (meta.author ?? "System");
  if (ctx.author && !/^(system|workshop)$/i.test(ctx.author) && !target) author = ctx.author;
  if (nested) {
    for (const chip of nested.chips) pushchip(chips, chip.label, chip.tone);
    pushmaterials(materials, nested.materials);
  }
  if (attrs.priority && attrs.priority !== "normal") {
    pushchip(chips, humanize(attrs.priority), attrs.priority === "critical" ? "warn" : "neutral");
  }
  if (attrs.kind) pushchip(chips, humanize(attrs.kind), "neutral");
  if (interactionid) pushchip(chips, "Interaction · " + shortid(interactionid), "neutral");
  return {
    body: stripstray(cleaned.text),
    author,
    icon: meta.icon,
    badge: meta.badge,
    tone: meta.tone,
    chips,
    materials,
    interactionid,
    kind: "system",
  };
}

function livefrom(seq: number | undefined, fallback: string, ctx: Unwrapcontext) {
  if (seq && ctx.posts?.length && ctx.agents?.length) {
    const hit = ctx.posts.find((row) => row.seq === seq);
    const live = hit?.author_agent_id ? ctx.agents.find((a) => a.id === hit.author_agent_id)?.name : undefined;
    if (live) return live;
  }
  return ishumanlabel(fallback) ? humanhandle : fallback;
}

function applyboard(
  attrs: Record<string, string>,
  inner: string,
  ctx: Unwrapcontext,
  chips: Bubblechip[],
  materials: Envelopematerial[],
): Unwrapped {
  const seq = attrs.seq ? Number(attrs.seq) : undefined;
  const from = livefrom(seq, attrs.from || "", ctx);
  if (attrs.materials) pushmaterials(materials, parsematerials(attrs.materials));
  const nested = extracttag(inner) ? unwrap(inner, { ...ctx, author: from || ctx.author }) : null;
  if (nested) {
    for (const chip of nested.chips) pushchip(chips, chip.label, chip.tone);
    pushmaterials(materials, nested.materials);
    if (seq) pushchip(chips, "Board #" + seq, "neutral");
    const generic = /^(system|workshop|board)$/i.test(from);
    const author = !generic && from ? from : nested.author;
    return {
      ...nested,
      author,
      icon: !generic && from ? roleicon(author, nested.kind, ctx) : nested.icon,
      chips,
      materials,
      seq,
    };
  }
  const cleaned = stripcli(unescape(inner));
  if (cleaned.interactionid) pushchip(chips, "Interaction · " + shortid(cleaned.interactionid), "neutral");
  const target = resolvegroup(attrs.group_id, ctx);
  const base = from || ctx.author || "Board";
  const author = target && !base.includes(target.title) ? formatgroup(target, ctx) + " · " + base : base;
  return {
    body: stripstray(cleaned.text),
    author,
    icon: roleicon(author, "board", ctx),
    badge: seq ? "Board #" + seq : "Board",
    tone: "accent",
    chips,
    materials,
    interactionid: cleaned.interactionid,
    seq,
    kind: "board",
  };
}

function applytask(
  attrs: Record<string, string>,
  inner: string,
  ctx: Unwrapcontext,
  chips: Bubblechip[],
  materials: Envelopematerial[],
): Unwrapped {
  if (attrs.materials) pushmaterials(materials, parsematerials(attrs.materials));
  if (attrs.kind) pushchip(chips, humanize(attrs.kind), "neutral");
  if (attrs.id) pushchip(chips, "Task · " + shortid(attrs.id), "neutral");
  const cleaned = stripcli(unescape(inner));
  const meta = taskbadge(attrs.action || "");
  return {
    body: stripstray(cleaned.text),
    author: attrs.from || ctx.author || "Task",
    icon: "task",
    badge: meta.badge,
    tone: meta.tone,
    chips,
    materials,
    interactionid: cleaned.interactionid,
    kind: "task",
  };
}

function applychannel(
  attrs: Record<string, string>,
  inner: string,
  chips: Bubblechip[],
  materials: Envelopematerial[],
): Unwrapped {
  const cleaned = stripcli(unescape(inner));
  const prefix = (attrs.channel_id || "").toLowerCase().includes("feishu") ? "Feishu" : "Channel";
  const author = attrs.sender ? prefix + " · " + attrs.sender : prefix;
  if (attrs.anchor) pushchip(chips, attrs.anchor, "neutral");
  if (attrs.reply_rights === "none") pushchip(chips, "Read-only", "neutral");
  return {
    body: stripstray(cleaned.text),
    author,
    icon: "feishu",
    badge: "Channel Ingress",
    tone: "accent",
    chips,
    materials,
    interactionid: cleaned.interactionid,
    kind: "channel",
  };
}

function inferkind(origin: string | undefined, board: boolean, parsed?: Envelopekind): Envelopekind {
  if (parsed) return parsed;
  if (board) return "board";
  if (origin === "board" || origin === "task" || origin === "system" || origin === "agent") return origin;
  return "human";
}

function fallback(raw: string, ctx: Unwrapcontext): Unwrapped {
  const legacy = striplegacy(raw);
  const cleaned = stripcli(legacy.text);
  const parsed = ctx.source ? parsesource(ctx.source) : {};
  const chips: Bubblechip[] = [];
  if (cleaned.interactionid) pushchip(chips, "Interaction · " + shortid(cleaned.interactionid), "neutral");
  const kind = inferkind(ctx.origin, legacy.board, parsed.kind);
  const base = {
    body: stripstray(cleaned.text),
    chips,
    materials: legacy.materials,
    interactionid: cleaned.interactionid,
    kind,
  };
  if (kind === "system") {
    const event = ctx.event || parsed.event;
    const meta = event
      ? eventmeta(event)
      : { badge: "System", tone: "neutral" as Envelopetone, icon: "system" as Sign };
    const name = ctx.author || parsed.author || meta.author || "System";
    return {
      ...base,
      author: /^workshop$/i.test(name) ? "System" : name,
      icon: meta.icon,
      badge: meta.badge,
      tone: meta.tone,
    };
  }
  if (kind === "board") {
    const seq = legacy.seq ?? parsed.seq;
    const author = livefrom(seq, legacy.author || parsed.author || ctx.author || "Board", ctx);
    const badge = seq ? "Board #" + seq : "Board";
    return { ...base, author, icon: roleicon(author, "board", ctx), badge, tone: "accent", seq };
  }
  if (kind === "task") {
    return { ...base, author: parsed.author || ctx.author || "Task", icon: "task", badge: "Task", tone: "accent" };
  }
  if (kind === "channel") {
    const author = parsed.author || ctx.author || "Channel";
    return { ...base, author, icon: "feishu", badge: "Channel Ingress", tone: "accent" };
  }
  const rawauthor = ctx.author || parsed.author || (kind === "agent" ? "Agent" : humanhandle);
  const author = kind === "human" && ishumanlabel(rawauthor) ? humanhandle : rawauthor;
  return { ...base, author, icon: roleicon(author, kind, ctx), tone: "neutral" };
}

export function unwrap(raw: string, ctx: Unwrapcontext = {}): Unwrapped {
  const found = extracttag(raw);
  if (!found) return fallback(raw, ctx);
  const chips: Bubblechip[] = [];
  const materials: Envelopematerial[] = [];
  let result: Unwrapped;
  if (found.tag === "workshop-board-batch") result = unwrapbatch(found.inner, ctx);
  else if (found.tag === "workshop-board") result = applyboard(found.attrs, found.inner, ctx, chips, materials);
  else if (found.tag === "workshop-system") result = applysystem(found.attrs, found.inner, ctx, chips, materials);
  else if (found.tag === "workshop-task") result = applytask(found.attrs, found.inner, ctx, chips, materials);
  else result = applychannel(found.attrs, found.inner, chips, materials);
  const tail = found.after && extracttag(found.after) ? unwrap(found.after, ctx).body : found.after;
  const combined = [found.before, result.body, tail]
    .map((part) => part.trim())
    .filter(Boolean)
    .join("\n\n");
  return { ...result, body: stripstray(combined) };
}

export function unpackpost(row: Post, groups: Group[], agents: Agent[], group?: Group, secretaryid?: string | null) {
  const author = postauthor(row, agents);
  return unwrap(row.body, { origin: row.origin, author, event: row.system_event, groups, agents, secretaryid, group });
}

export function previewtext(raw: string, limit = 140) {
  const clean = unwrap(raw).body.replace(/\s+/g, " ").trim();
  return clean.length > limit ? clean.slice(0, limit) + "…" : clean;
}
