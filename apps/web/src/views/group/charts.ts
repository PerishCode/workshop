import type { Bucket, Dashboard, Topstreak } from "@workshop/client";
import { baroption, donutoption, splitoption, streakoption, type Option, type Tone } from "@workshop/chart";
import { duration, percent, tokens } from "../../lib/format";

export function hasusage(dash: Dashboard): boolean {
  return dash.usage.turns > 0 || dash.usage.total.total > 0;
}

export function tokenoption(dash: Dashboard): Option {
  const usage = dash.usage.total;
  return donutoption({
    items: [
      { name: "Input", value: usage.input, tone: "accent" },
      { name: "Cached", value: usage.cached, tone: "ok" },
      { name: "Output", value: usage.output, tone: "warn" },
    ],
    total: tokens(usage.total),
    caption: "total tokens",
    unit: "tokens",
    legend: true,
  });
}

function bucketrows(rows: Bucket[]): Bucket[] {
  return rows.slice(0, 8);
}

function bucketmeta(rows: Bucket[]): string[] {
  return rows.map((row) => `${row.turns} turns · ${duration(row.duration_ms)}`);
}

export function spendoption(dash: Dashboard): Option {
  const rows = bucketrows(dash.usage.by_model.length ? dash.usage.by_model : dash.usage.by_harness);
  const meta = bucketmeta(rows);
  return baroption({
    categories: rows.map((row) => row.label),
    horizontal: true,
    stacked: true,
    unit: "tokens",
    legend: true,
    series: [
      { name: "Input", data: rows.map((row) => row.usage.input), tone: "accent", meta },
      { name: "Cached", data: rows.map((row) => row.usage.cached), tone: "ok", meta },
      { name: "Output", data: rows.map((row) => row.usage.output), tone: "warn", meta },
    ],
  });
}

export function groupoption(dash: Dashboard): Option {
  const rows = bucketrows(dash.usage.by_group);
  const meta = bucketmeta(rows);
  return baroption({
    categories: rows.map((row) => row.label),
    horizontal: true,
    stacked: true,
    unit: "tokens",
    legend: true,
    series: [
      { name: "Input", data: rows.map((row) => row.usage.input), tone: "accent", meta },
      { name: "Cached", data: rows.map((row) => row.usage.cached), tone: "ok", meta },
      { name: "Output", data: rows.map((row) => row.usage.output), tone: "warn", meta },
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
    categories: rows.map((row) => row.label),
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
  return rows.map((row) => `${row.label} ${percent(row.success_rate ?? 0)}`).join(" · ");
}
