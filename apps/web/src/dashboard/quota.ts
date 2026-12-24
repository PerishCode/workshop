import type { Bucket, Dashboard, Quotasnapshot, Usage } from "@workshop/client";
import { tokens } from "../lib/format";

export type Costmode = "tokens" | "quota";

export interface Weightinput {
  key?: string;
  model?: string;
  harness?: string;
  tier?: string;
}

export const costmodes: { label: string; value: Costmode }[] = [
  { label: "Physical Tokens", value: "tokens" },
  { label: "Est. Quota Units", value: "quota" },
];

export const quotalegend = "1x micro (Lathe light/check) · 3x light · 8x standard (agy/sol) · 25x heavy";

export interface Quotavelocity {
  remaining: number;
  burn: number | null;
  runway: number | null;
  window: string;
}

type Quotasample = Quotasnapshot & { "captured_at"?: string };

function bucket(snapshot: Quotasnapshot) {
  const buckets = snapshot.providers.flatMap((provider) => provider.buckets);
  return buckets.find((item) => item.window === "5h") ?? buckets.find((item) => item.window === "6h") ?? buckets[0];
}

export function quotavelocity(snapshot?: Quotasnapshot, history: Quotasnapshot[] = []): Quotavelocity | null {
  const current = snapshot && bucket(snapshot);
  if (!current) return null;
  const samples = history
    .map((item) => ({ item, at: Date.parse((item as Quotasample)["captured_at"] ?? item.refreshed_at ?? "") }))
    .filter((row) => row.item.providers.length && Number.isFinite(row.at))
    .sort((a, b) => a.at - b.at);
  const first = samples.find((row) => bucket(row.item)?.id === current.id);
  if (!first || first.at >= Date.now())
    return { remaining: current.remaining_pct, burn: null, runway: null, window: current.window };
  const hours = (Date.now() - first.at) / 3600000;
  const burn =
    Math.max(0, (bucket(first.item)?.remaining_pct ?? current.remaining_pct) - current.remaining_pct) / hours;
  return {
    remaining: current.remaining_pct,
    burn: burn || null,
    runway: burn > 0 ? current.remaining_pct / burn : null,
    window: current.window,
  };
}

const piword = /(^|[\s:/-])(pi|lathe)([\s:/-]|$)/;

function normalize(value?: string): string {
  return (value ?? "").trim().toLowerCase();
}

function splitkey(raw: string): { harness: string; model: string } {
  const sep = raw.indexOf(":");
  if (sep > 0) return { harness: raw.slice(0, sep), model: raw.slice(sep + 1) };
  return { harness: "", model: raw };
}

export function quotaweight(input: Weightinput): number {
  const raw = normalize(input.key);
  const parsed = splitkey(raw);
  const harness = normalize(input.harness) || parsed.harness;
  const model = normalize(input.model) || parsed.model;
  const tier = normalize(input.tier);
  const text = [harness, model, raw].filter(Boolean).join(" ");

  if (text.includes("lathe-gemini-standard") || (text.includes("gemini-standard") && tier === "standard")) {
    return 8;
  }
  if (text.includes("lathe-gemini-light") || (text.includes("gemini-light") && tier === "light")) {
    return 3;
  }
  if (
    harness === "pi" ||
    text.includes("pi-light") ||
    text.includes("pi-check") ||
    text.includes("lathe-light") ||
    text.includes("lathe-check") ||
    text.includes("deepseek-flash") ||
    (text.includes("deepseek") && (tier === "micro" || tier === "light"))
  ) {
    return 1;
  }
  if (text.includes("codex-sol-standard") || (text.includes("gpt-6.2-sol") && tier === "standard")) {
    return 8;
  }
  if (
    text.includes("gpt-6.3-astra") ||
    text.includes("codex-standard") ||
    text.includes("codex-heavy") ||
    text.includes("gemini-4-neon-high") ||
    text.includes("agy-neon-standard") ||
    text.includes("gemini-4-carbon-high") ||
    text.includes("carbon-high") ||
    text.includes("agy-heavy") ||
    tier === "heavy"
  ) {
    return 25;
  }
  if (
    text.includes("gemini-helium-medium") ||
    text.includes("agy-light") ||
    text.includes("gpt-6.2-sol") ||
    text.includes("codex-light")
  ) {
    return 3;
  }
  if (text.includes("gemini-helium-high") || text.includes("agy-standard")) return 8;
  if (tier === "light") return 3;
  if (tier === "micro") return 1;
  if (tier === "standard") return 8;
  if (text.includes("astra") || text.includes("neon-high")) return 25;
  if (piword.test(text)) return 1;
  return 8;
}

export function bucketweight(row: Bucket): number {
  return quotaweight({ key: row.key, model: row.label });
}

export function weighttag(weight: number): string {
  return weight + "x";
}

export function quotavalue(count: number, weight: number): number {
  if (!Number.isFinite(count) || count <= 0) return 0;
  return Math.round(count * weight);
}

export function weightedusage(usage: Usage, weight: number): Usage {
  return {
    input: quotavalue(usage.input, weight),
    cached: quotavalue(usage.cached, weight),
    output: quotavalue(usage.output, weight),
    total: quotavalue(usage.total, weight),
  };
}

export function formatcost(value: number, mode: Costmode): string {
  return mode === "quota" ? tokens(value) + "u" : tokens(value);
}

export function weightsource(dash: Dashboard): Bucket[] {
  return dash.usage.by_model.length ? dash.usage.by_model : dash.usage.by_harness;
}

export function weightedmix(dash: Dashboard): Usage {
  const rows = weightsource(dash);
  if (!rows.length) return weightedusage(dash.usage.total, 1);
  let input = 0;
  let cached = 0;
  let output = 0;
  let total = 0;
  for (const row of rows) {
    const scaled = weightedusage(row.usage, bucketweight(row));
    input += scaled.input;
    cached += scaled.cached;
    output += scaled.output;
    total += scaled.total;
  }
  return { input, cached, output, total };
}

export function quotaratio(dash: Dashboard): number {
  const base = dash.usage.total.total;
  if (!Number.isFinite(base) || base <= 0) return 1;
  const rows = weightsource(dash);
  if (!rows.length) return 1;
  const weighed = weightedmix(dash).total;
  const raw = rows.reduce((sum, row) => sum + row.usage.total, 0);
  return raw > 0 ? weighed / raw : weighed / base;
}

export function costusage(dash: Dashboard, mode: Costmode): Usage {
  return mode === "quota" ? weightedmix(dash) : dash.usage.total;
}

export function harnesscost(dash: Dashboard, row: Bucket, mode: Costmode): { total: number; weight: string } {
  if (mode === "tokens") return { total: row.usage.total, weight: "" };
  const matches = dash.usage.by_model.filter((item) => splitkey(normalize(item.key)).harness === normalize(row.key));
  if (!matches.length) {
    const weight = bucketweight(row);
    return { total: quotavalue(row.usage.total, weight), weight: weighttag(weight) };
  }
  const seen = new Set<number>();
  let total = 0;
  for (const item of matches) {
    const weight = bucketweight(item);
    seen.add(weight);
    total += quotavalue(item.usage.total, weight);
  }
  const labels = [...seen].sort((a, b) => a - b).map(weighttag);
  return { total, weight: labels.join("/") };
}
