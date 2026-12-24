import type { Bucket, Dashboard, Topstreak } from "@workshop/client";
import { baroption, donutoption, splitoption, streakoption, type Option, type Tone } from "@workshop/chart";
import {
  bucketweight,
  costusage,
  formatcost,
  quotaratio,
  weightedusage,
  weighttag,
  type Costmode,
} from "../../dashboard/quota";
import { billable, effectiveweight, exactquota, quotaunits, share } from "../../dashboard/telemetry";
import { displaylabel, duration, percent, tokens } from "../../lib/format";
import { metricvalue, type Metricmode } from "../../dashboard/telemetry";

function metricname(metric: Metricmode): string {
  if (metric === "quota") return "Est. Quota Units";
  if (metric === "turns") return "Turns";
  return "Raw Tokens";
}

export function hasusage(dash: Dashboard): boolean {
  return dash.usage.turns > 0 || dash.usage.total.total > 0;
}

function uncached(usage: { input: number; cached: number }): number {
  return Math.max(0, usage.input - usage.cached);
}

export function tokenoption(dash: Dashboard, mode: Costmode = "tokens"): Option {
  const usage = costusage(dash, mode);
  const total = mode === "quota" ? exactquota(dash.usage) : usage.total;
  return donutoption({
    items: [
      { name: "Uncached", value: uncached(usage), tone: "accent" },
      { name: "Cached", value: usage.cached, tone: "ok" },
      { name: "Output", value: usage.output, tone: "warn" },
    ],
    total: formatcost(total, mode),
    caption: mode === "quota" ? "est. quota units" : "total tokens",
    unit: mode === "quota" ? "count" : "tokens",
    legend: true,
  });
}

function byusage(rows: Bucket[]): Bucket[] {
  return [...rows].sort((a, b) => b.usage.total - a.usage.total || b.turns - a.turns || a.key.localeCompare(b.key));
}

function harnessof(row: Bucket): string {
  const sep = row.key.indexOf(":");
  return sep > 0 ? row.key.slice(0, sep) : row.key;
}

export function harnessrows(dash: Dashboard): Bucket[] {
  return byusage(dash.usage.by_harness);
}

function bucketrows(rows: Bucket[], limit = 8): Bucket[] {
  return byusage(rows).slice(0, limit);
}

function spendrows(dash: Dashboard, limit = 8): Bucket[] {
  const source = dash.usage.by_model.length ? dash.usage.by_model : dash.usage.by_harness;
  const sorted = byusage(source);
  if (sorted.length <= limit) return sorted;
  const chosen: Bucket[] = [];
  const seen = new Set<string>();
  const picked = new Set<string>();
  for (const row of sorted) {
    const harness = harnessof(row);
    if (seen.has(harness) || chosen.length >= limit) continue;
    seen.add(harness);
    picked.add(row.key);
    chosen.push(row);
  }
  for (const row of sorted) {
    if (chosen.length >= limit) break;
    if (picked.has(row.key)) continue;
    picked.add(row.key);
    chosen.push(row);
  }
  return byusage(chosen);
}

function bucketmeta(rows: Bucket[], prefix = ""): string[] {
  return rows.map((row) => `${prefix}${row.turns} turns · ${duration(row.duration_ms)}`);
}

function weightedparts(row: Bucket): { input: number; cached: number; output: number } {
  const physical = billable(row);
  const scale = physical > 0 ? quotaunits(row) / physical : effectiveweight(row);
  return {
    input: uncached(row.usage) * scale,
    cached: row.usage.cached * scale,
    output: row.usage.output * scale,
  };
}

function modelmeta(rows: Bucket[], mode: Costmode): string[] {
  return rows.map((row) => {
    const sep = row.key.indexOf(":");
    const harness = sep > 0 ? `${row.key.slice(0, sep)} · ` : "";
    const weight = mode === "quota" ? `${weighttag(bucketweight(row))} · ` : "";
    return `${weight}${displaylabel(harness)}${row.turns} turns · ${duration(row.duration_ms)}`;
  });
}

function sortweighted(rows: Bucket[]): Bucket[] {
  return [...rows].sort((a, b) => {
    const diff = b.usage.total * bucketweight(b) - a.usage.total * bucketweight(a);
    return diff || b.turns - a.turns || a.key.localeCompare(b.key);
  });
}

export type Billingmode = "billable" | "all";

export const billingmodes = [
  { label: "Billable (Uncached + Output)", value: "billable" },
  { label: "All (incl. Cached)", value: "all" },
];

function tooltipmeta(dash: Dashboard, rows: Bucket[]): string[] {
  return rows.map((row) => {
    const uncachedvalue = uncached(row.usage);
    const hit = row.usage.input > 0 ? row.usage.cached / row.usage.input : dash.usage.cache_hit_rate;
    return `Uncached ${tokens(uncachedvalue)} · Cached ${tokens(row.usage.cached)} · Output ${tokens(row.usage.output)} · Cache hit ${percent(hit)}`;
  });
}

export function spendoption(
  dash: Dashboard,
  mode: Costmode = "tokens",
  billing: Billingmode = "billable",
  metric?: Metricmode,
): Option {
  const picked = spendrows(dash);
  const rows = metric === "quota" || (!metric && mode === "quota") ? sortweighted(picked) : picked;
  const meta = modelmeta(rows, mode);
  if (metric === "quota" || metric === "turns" || metric === "raw") {
    return baroption({
      categories: rows.map((row) => displaylabel(row.label)),
      horizontal: true,
      stacked: false,
      unit: metric === "quota" || metric === "turns" ? "count" : "tokens",
      legend: false,
      series: [{ name: metricname(metric), data: rows.map((row) => metricvalue(row, metric)), tone: "accent", meta }],
    });
  }
  const usages = rows.map((row) => (mode === "quota" ? weightedusage(row.usage, bucketweight(row)) : row.usage));
  const details = tooltipmeta(dash, rows);
  return baroption({
    categories: rows.map((row) => displaylabel(row.label)),
    horizontal: true,
    stacked: true,
    unit: mode === "quota" ? "count" : "tokens",
    legend: true,
    series: [
      { name: "Uncached", data: usages.map((row) => uncached(row)), tone: "accent", meta: details },
      {
        name: "Cached",
        data: usages.map((row) => (billing === "all" ? row.cached : 0)),
        tooltip: usages.map((row) => row.cached),
        tone: "ok",
        opacity: billing === "all" ? 0.28 : 0,
        meta: details,
      },
      { name: "Output", data: usages.map((row) => row.output), tone: "warn", meta: details },
    ],
  });
}

export function groupoption(dash: Dashboard, mode: Costmode = "tokens"): Option {
  const rows = bucketrows(dash.usage.by_group);
  const physicaltotal = Math.max(0, dash.usage.total.input - dash.usage.total.cached) + dash.usage.total.output;
  const meta = rows.map((row) => {
    const turns = share(row.turns, dash.usage.turns);
    const physical = share(billable(row), physicaltotal);
    const exact = share(
      quotaunits(row),
      rows.reduce((sum, item) => sum + quotaunits(item), 0),
    );
    const weight = effectiveweight(row).toFixed(1);
    return mode === "quota"
      ? `${row.turns} turns · Turns ${turns.toFixed(1)}% · Physical ${physical.toFixed(1)}% · Exact QU ${exact.toFixed(1)}% · ${weight}x`
      : bucketmeta([row])[0];
  });
  const usages = rows.map((row) => (mode === "quota" ? weightedparts(row) : row.usage));
  return baroption({
    categories: rows.map((row) => displaylabel(row.label)),
    horizontal: true,
    stacked: true,
    unit: mode === "quota" ? "count" : "tokens",
    legend: true,
    series: [
      { name: "Uncached", data: usages.map((row) => row.input), tone: "accent", meta },
      { name: "Cached", data: usages.map((row) => row.cached), tone: "ok", meta },
      { name: "Output", data: usages.map((row) => row.output), tone: "warn", meta },
    ],
  });
}

export function streakchart(dash: Dashboard): Option {
  const ops = dash.operations;
  if (!ops) return streakoption({ buckets: [] });
  if (ops.by_category.length > 0) {
    return streakoption({
      categories: ops.by_category.map((row) => ({
        category: row.category,
        ops: row.ops,
        ge3ops: row.streak_ge3_ops,
        duration: row.duration_ms,
        waves: row.avg_serial_waves,
      })),
    });
  }
  return streakoption({
    buckets: ops.buckets.map((row) => ({
      bucket: row.bucket,
      streaks: row.streaks,
      ops: row.ops,
      duration: row.duration_ms,
      ratio: row.ops_ratio,
    })),
  });
}

export function reliabilityoption(dash: Dashboard): Option {
  const rows = dash.usage.by_harness;
  if (!rows.length) {
    const qual = dash.quality;
    return splitoption({
      unit: "count",
      stacked: false,
      items: [
        { label: "Completed", value: qual.completed_turns ?? 0, tone: "ok" },
        { label: "Failed", value: qual.failed_turns, tone: "danger" },
        { label: "Limited", value: qual.limited_turns, tone: "warn" },
        { label: "Unknown", value: qual.unknown_turns ?? 0, tone: "neutral" },
      ],
    });
  }
  const meta = rows.map((row) => {
    const done = row.completed_turns ?? 0;
    const ended = row.ended_turns ?? row.turns;
    return `${done}/${ended} completed · ${tokens(row.usage.total)} tok`;
  });
  return baroption({
    categories: rows.map((row) => displaylabel(row.label)),
    horizontal: true,
    stacked: false,
    unit: "percent",
    legend: false,
    max: 100,
    series: [
      { name: "Success rate", tone: "ok", data: rows.map((row) => Math.round((row.success_rate ?? 0) * 100)), meta },
    ],
  });
}

export function efficiencyoption(dash: Dashboard): Option {
  const eff = dash.efficiency;
  return splitoption({
    unit: "duration",
    stacked: false,
    items: [
      { label: "Avg Turn", value: eff.avg_turn_ms, tone: "accent" },
      { label: "Avg Exec", value: eff.avg_exec_ms ?? 0, tone: "ok" },
      { label: "Settle Lag", value: eff.avg_settle_lag_ms ?? 0, tone: "warn" },
      { label: "P90 Cycle", value: eff.p90_task_cycle_ms ?? 0, tone: "neutral" },
    ],
  });
}

export function topstreaks(dash: Dashboard): Topstreak[] {
  return dash.operations?.top_streaks.slice(0, 3) ?? [];
}

export function streaktone(ops: number): Tone {
  if (ops >= 7) return "danger";
  if (ops >= 4) return "warn";
  return "accent";
}

export function frictioncount(dash: Dashboard): number {
  return (dash.fleet.inbox_timeouts ?? 0) + (dash.fleet.stalled_turns?.length ?? 0);
}

export function reliabilitytone(dash: Dashboard): Tone {
  if (dash.quality.failed_turns > 0 || (dash.quality.unknown_turns ?? 0) > 0) return "danger";
  if (frictioncount(dash) > 0 || (dash.quality.wasted_time_ratio ?? 0) >= 0.15) return "warn";
  return "ok";
}

export function harnesssummary(dash: Dashboard): string {
  const rows = dash.usage.by_harness;
  if (!rows.length) return "No harness runs yet";
  return rows.map((row) => `${displaylabel(row.label)} ${percent(row.success_rate ?? 0)}`).join(" · ");
}
