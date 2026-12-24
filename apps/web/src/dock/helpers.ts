import { ApiError } from "@workshop/client";
import type {
  Group,
  Interaction,
  Interactschema,
  Provider,
  Providerprobe,
  Timeoutpolicy,
  Quotabucket,
  Quotaprovider,
  Quotasnapshot,
  Stepstatus,
  Task,
  Taskphase,
} from "@workshop/client";
import type { Provenance, Sign } from "@workshop/components";
import { displaylabel } from "../lib/format";
import type { Tone } from "../lib/format";

export interface Pill {
  id: string;
  provider: string;
  icon: Sign;
  label: string;
  aria?: string;
  pct: number;
  tone: "ok" | "warn" | "danger";
  stale?: boolean;
  error?: string | null;
}

interface Candidate {
  pill: Pill;
  base: string;
  bucket: Quotabucket;
}

export interface Liveentry {
  task: Task;
  group: Group;
}

const windowlike = /^(\d+\s*[a-z]+|weekly|daily|monthly|hourly|session|week|day|month)\b/i;

export function inflight(task: Task) {
  return task.status !== "settled" && task.status !== "cancelled";
}

export function phaseof(task: Task): Taskphase {
  if (task.phase) return task.phase;
  if (task.status === "submitted") return "review";
  if (task.status === "rejected") return "blocked";
  if (task.status === "verified" || task.status === "settled") return "done";
  return "working";
}

export function progressof(task: Task): number | null {
  if (typeof task.progress === "number") return Math.max(0, Math.min(100, Math.round(task.progress)));
  const steps = task.steps ?? [];
  if (steps.length) return Math.round((steps.filter((row) => row.status === "done").length / steps.length) * 100);
  return phaseof(task) === "done" ? 100 : null;
}

export function phasetone(phase: Taskphase): Tone {
  if (phase === "working" || phase === "verifying") return "accent";
  if (phase === "review") return "warn";
  if (phase === "blocked") return "danger";
  if (phase === "done") return "ok";
  return "neutral";
}

export function steptone(status: Stepstatus): Tone {
  if (status === "done") return "ok";
  if (status === "doing") return "accent";
  if (status === "blocked") return "danger";
  return "neutral";
}

export function quotatone(remaining: number): "ok" | "warn" | "danger" {
  if (remaining < 15) return "danger";
  if (remaining < 30) return "warn";
  return "ok";
}

export function livetasks(tasks: Task[], groups: Group[]): Liveentry[] {
  const index = new Map(groups.map((row) => [row.id, row]));
  const rows: Liveentry[] = [];
  for (const task of tasks) {
    const group = index.get(task.group_id);
    if (group && inflight(task)) rows.push({ task, group });
  }
  return rows.sort((a, b) => b.task.updated_at.localeCompare(a.task.updated_at));
}

export function settledprogress(tasks: Task[]): number | null {
  const values = tasks.map(progressof).filter((value): value is number => value !== null);
  if (!values.length) return null;
  return Math.round(values.reduce((sum, value) => sum + value, 0) / values.length);
}

export function working(tasks: Task[]) {
  return tasks.some((row) => {
    const phase = phaseof(row);
    return phase === "working" || phase === "verifying";
  });
}

const claudepattern = /3p|claude/i;

export function visiblebucket(
  provider: Pick<Quotaprovider, "id" | "label">,
  bucket: Pick<Quotabucket, "id" | "label">,
) {
  const id = provider.id.trim().toLowerCase();
  if (id === "antigravity" || id === "agy") {
    if (claudepattern.test(bucket.id) || /claude/i.test(bucket.label)) return false;
  }
  return true;
}

export function filterquota(snapshot: Quotasnapshot): Quotasnapshot {
  const providers = snapshot.providers
    .map((provider) => ({
      ...provider,
      buckets: provider.buckets.filter((bucket) => visiblebucket(provider, bucket)),
    }))
    .filter((provider) => (provider.status !== "ok" && provider.status !== "stale") || provider.buckets.length > 0);
  return { ...snapshot, providers };
}

export function providericon(provider: Pick<Quotaprovider, "id" | "label">): Sign {
  const id = provider.id.trim().toLowerCase();
  if (id === "antigravity" || id === "agy") return "gemini";
  if (id === "codex") return "codex";
  if (id === "pi") return "pi";
  return "quota";
}

function source(provider: Quotaprovider) {
  const id = provider.id.trim().toLowerCase();
  if (id === "antigravity" || id === "agy") return "Gemini";
  if (id === "codex") return "Codex";
  if (id === "pi") return "Lathe";
  return displaylabel(provider.label.trim() || id);
}

export function range(window: string) {
  const lower = window.trim().toLowerCase();
  if (lower === "7d" || lower === "weekly" || lower === "week") return "weekly";
  return lower;
}

function pool(provider: Quotaprovider, bucket: Quotabucket) {
  const raw = bucket.label.split("·")[0].trim().toLowerCase();
  const stripped = raw.replace(/^(antigravity|agy|gemini|codex|lathe|pi)\s*/i, "").trim();
  if (!stripped || windowlike.test(stripped) || stripped === bucket.window.trim().toLowerCase()) return "";
  return stripped;
}

function pillbase(provider: Quotaprovider, bucket: Quotabucket) {
  const extra = pool(provider, bucket);
  return [source(provider), extra].filter(Boolean).join(" ");
}

export function bucketlabel(provider: Quotaprovider, bucket: Quotabucket) {
  const extra = pool(provider, bucket);
  return [source(provider), extra, range(bucket.window)].filter(Boolean).join(" ");
}

export function pilllabel(provider: Quotaprovider, bucket: Quotabucket, withwindow = false) {
  const base = pillbase(provider, bucket);
  const win = range(bucket.window);
  if (!withwindow && win === "weekly") return base;
  return win ? base + " · " + win : base;
}

function siblinghint(provider: Quotaprovider, bucket: Quotabucket) {
  if (range(bucket.window) !== "weekly") return "";
  const other =
    provider.buckets.find((row) => row.id !== bucket.id && range(row.window) === "5h") ??
    provider.buckets.find((row) => row.id !== bucket.id && range(row.window) !== "weekly");
  if (!other) return "";
  const pct = Math.max(0, Math.min(100, Math.round(other.remaining_pct)));
  return " · " + range(other.window) + " " + pct + "%";
}

function pillaria(provider: Quotaprovider, bucket: Quotabucket, pct: number) {
  const main = bucketlabel(provider, bucket) + " " + pct + "%";
  const hint = siblinghint(provider, bucket);
  const stale = provider.status === "stale" ? " (stale)" : "";
  return main + hint + stale;
}

function countlabels(rows: Pill[]) {
  const tally = new Map<string, number>();
  for (const row of rows) tally.set(row.label, (tally.get(row.label) ?? 0) + 1);
  return tally;
}

function resolvecollisions(rows: Candidate[]) {
  const first = countlabels(rows.map((row) => row.pill));
  for (const row of rows) {
    if ((first.get(row.pill.label) ?? 0) <= 1) continue;
    const win = row.bucket.window.trim().toLowerCase() || range(row.bucket.window);
    if (win) row.pill.label = row.base + " · " + win;
  }
  const second = countlabels(rows.map((row) => row.pill));
  for (const row of rows) {
    if ((second.get(row.pill.label) ?? 0) <= 1) continue;
    row.pill.label = row.base + " · " + row.bucket.id;
  }
}

function makepick(provider: Quotaprovider, bucket: Quotabucket): Candidate {
  const pct = Math.max(0, Math.min(100, Math.round(bucket.remaining_pct)));
  return {
    base: pillbase(provider, bucket),
    bucket,
    pill: {
      id: provider.id + ":" + bucket.id,
      provider: provider.id,
      icon: providericon(provider),
      label: pilllabel(provider, bucket),
      aria: pillaria(provider, bucket, pct),
      pct,
      tone: quotatone(pct),
      stale: provider.status === "stale",
      error: provider.error,
    },
  };
}

export function pills(snapshot: Quotasnapshot, limit = 4): Pill[] {
  const filtered = filterquota(snapshot);
  const picks: Candidate[] = [];
  for (const provider of filtered.providers) {
    if (!provider.buckets.length) continue;
    const weekly = provider.buckets.filter((bucket) => range(bucket.window) === "weekly");
    const chosen = weekly.length
      ? weekly
      : [...provider.buckets].sort((a, b) => a.remaining_pct - b.remaining_pct).slice(0, 1);
    for (const bucket of chosen) picks.push(makepick(provider, bucket));
  }
  const visible = picks.sort((a, b) => a.pill.pct - b.pill.pct).slice(0, limit);
  resolvecollisions(visible);
  return visible.map((row) => row.pill);
}

export function resetlabel(iso?: string | null, now = Date.now()) {
  if (!iso) return "";
  const target = Date.parse(iso);
  if (!Number.isFinite(target)) return "";
  const mins = Math.round((target - now) / 60000);
  if (mins <= 0) return "resetting now";
  if (mins < 60) return "resets in " + mins + "m";
  const hours = Math.floor(mins / 60);
  if (hours < 24) return "resets in " + hours + "h " + (mins % 60) + "m";
  return "resets in " + Math.floor(hours / 24) + "d " + (hours % 24) + "h";
}

const rank = { critical: 0, high: 1, normal: 2 } as const;

export function ishumantarget(target: string) {
  return /^(?:hanyuanxi(?:#human)?|operator|human)$/i.test(target.trim());
}

export function pendingdecisions(items: Interaction[]) {
  return items
    .filter((row) => (row.status === "pending" || row.status === "held") && ishumantarget(row.target))
    .sort((a, b) => rank[a.priority] - rank[b.priority] || Date.parse(a.expires_at) - Date.parse(b.expires_at));
}

const hints: Record<Timeoutpolicy, string> = {
  adopt_default: "adopts default",
  escalate: "escalates",
  hold: "holds until human",
  expire: "expires",
};

export function countdown(expires: string, now: number, policy: Timeoutpolicy) {
  const left = Math.ceil((Date.parse(expires) - now) / 1000);
  if (!Number.isFinite(left)) return hints[policy];
  if (left <= 0) return policy === "hold" ? hints.hold : "expired";
  const hours = Math.floor(left / 3600);
  const mins = Math.floor((left % 3600) / 60);
  const secs = String(left % 60).padStart(2, "0");
  const clock = hours ? hours + "h " + String(mins).padStart(2, "0") + "m" : mins + "m " + secs + "s";
  return clock + " · " + hints[policy];
}

export function schemadefault(schema: Interactschema): Record<string, unknown> {
  if (schema.default && Object.keys(schema.default).length) return schema.default;
  const found: Record<string, unknown> = {};
  for (const [key, prop] of Object.entries(schema.properties))
    if (prop.default !== undefined) found[key] = prop.default;
  const covered = (schema.required ?? []).every((key) => key in found);
  return covered ? found : {};
}

export function grouppath(groups: Group[], id: string) {
  const names: string[] = [];
  let current = groups.find((row) => row.id === id);
  while (current && names.length < 4) {
    names.unshift(current.title);
    const parent: string | null | undefined = current.parent_group_id;
    current = parent ? groups.find((row) => row.id === parent) : undefined;
  }
  return names.join(" / ");
}

export function scopesummary(raw?: string | null): string | undefined {
  const text = raw?.trim() ?? "";
  if (!text) return undefined;
  const line = text.split(/\r?\n/)[0].trim();
  const hit = /^(.+?[。！？]|.+?\.(?=\s|$))/.exec(line);
  const first = (hit ? hit[1] : line).trim();
  return first.length > 140 ? first.slice(0, 139).trimEnd() + "…" : first;
}

export function routelabel(item: Pick<Interaction, "route" | "target" | "note">): { label: string; reviewed: boolean } {
  if (item.route === "direct") return { label: "直通", reviewed: false };
  if (item.note?.trim()) return { label: "逐级上升 · 秘书处已复核", reviewed: true };
  return { label: "逐级上升", reviewed: false };
}

export function provenanceof(item: Interaction, groups: Group[], tasks: Task[] = []): Provenance {
  const group = groups.find((row) => row.id === item.source_group_id);
  const path = grouppath(groups, item.source_group_id);
  const title = group?.title || path || item.source_group_id;
  const route = routelabel(item);
  const task = item.task_id ? tasks.find((row) => row.id === item.task_id)?.title : undefined;
  return {
    group: title,
    groupid: group?.id,
    path: path && path !== title ? path : undefined,
    scope: scopesummary(group?.scope ?? group?.goal),
    route: route.label,
    reviewed: route.reviewed,
    task,
  };
}

export function providerhost(raw: string): string {
  try {
    return new URL(raw).host || raw;
  } catch {
    return raw.replace(/^https?:\/\//i, "").split("/")[0] || raw;
  }
}

export function probelabel(result: Providerprobe): string {
  const head = result.ok ? "ok" : "error";
  const code = result.http_status === null ? "" : " " + result.http_status;
  return head + code + " · " + result.latency_ms + "ms";
}

export function failedprobe(item: Provider, error: unknown): Providerprobe {
  const status = error instanceof ApiError ? error.status : null;
  const message = error instanceof Error ? error.message : String(error);
  return {
    ok: false,
    provider: item.name,
    provider_id: item.id,
    harness: item.harness,
    wire_api: item.wire_api,
    endpoint: item.base_url,
    model: null,
    http_status: status,
    latency_ms: 0,
    response_preview: null,
    error: message || "Probe request failed",
  };
}
