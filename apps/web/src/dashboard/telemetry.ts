import type { Bucket, Dashboard, Usagemetrics } from "@workshop/client";
import { bucketweight } from "./quota";

export type Metricmode = "quota" | "billable" | "raw" | "turns";

export const metricmodes = [
  { label: "Est. Quota Units", value: "quota" },
  { label: "Billable Tokens", value: "billable" },
  { label: "Raw Tokens", value: "raw" },
  { label: "Turns", value: "turns" },
] as const;

export function usagebreakdown(usage: Usagemetrics) {
  return {
    roles: usage.breakdown?.by_role ?? usage.by_role ?? [],
    origins: usage.breakdown?.coordination_by_origin ?? usage.coordination_by_origin ?? [],
  };
}

export function billable(row: Bucket): number {
  return row.billable_tokens ?? Math.max(0, row.usage.input - row.usage.cached) + row.usage.output;
}

export function cachepct(row: Bucket): number {
  return row.cache_hit_pct ?? (row.usage.input > 0 ? (row.usage.cached / row.usage.input) * 100 : 0);
}

export function quotaunits(row: Bucket): number {
  return row.weighted_quota_units ?? billable(row) * (row.quota_weight ?? bucketweight(row));
}

export function effectiveweight(row: Bucket): number {
  if (row.effective_weight !== undefined) return row.effective_weight;
  if (row.weighted_quota_units === undefined) return row.quota_weight ?? bucketweight(row);
  const base = billable(row);
  return base > 0 ? quotaunits(row) / base : (row.quota_weight ?? bucketweight(row));
}

export function exactquota(usage: Usagemetrics): number {
  if (usage.exact_quota_units !== undefined) return usage.exact_quota_units;
  const rows = usage.by_model.length ? usage.by_model : usage.by_harness.length ? usage.by_harness : usage.by_group;
  return rows.reduce((sum, row) => sum + quotaunits(row), 0);
}

export function metricvalue(row: Bucket, mode: Metricmode): number {
  if (mode === "quota") return quotaunits(row);
  if (mode === "billable") return billable(row);
  if (mode === "turns") return row.turns;
  return row.usage.total;
}

export function share(value: number, total: number): number {
  return total > 0 ? (value / total) * 100 : 0;
}

function normalized(value: string): string {
  return value.toLowerCase().replace(/[\s-]+/g, "_");
}

function coordination(key: string): boolean {
  return ["root_leader", "root", "secretary", "deputy", "group_leader", "leader", "coordinator"].includes(
    normalized(key),
  );
}

function execution(key: string): boolean {
  const value = normalized(key);
  return (
    value === "worker" ||
    value === "leaf" ||
    value === "leaf_worker" ||
    value === "execution" ||
    value.includes("worker")
  );
}

export interface Splitmetric {
  coordination: number;
  execution: number;
  coordinationpct: number;
  executionpct: number;
}

function splitmetric(coordinationvalue: number, executionvalue: number): Splitmetric {
  const total = coordinationvalue + executionvalue;
  return {
    coordination: coordinationvalue,
    execution: executionvalue,
    coordinationpct: share(coordinationvalue, total),
    executionpct: share(executionvalue, total),
  };
}

export function rolesplit(dash: Dashboard): { turns: Splitmetric; billable: Splitmetric; quota: Splitmetric } | null {
  const roles = usagebreakdown(dash.usage).roles;
  let coordturns = 0;
  let execturns = 0;
  let coordbillable = 0;
  let execbillable = 0;
  let coordquota = 0;
  let execquota = 0;
  for (const row of roles) {
    if (coordination(row.key)) {
      coordturns += row.turns;
      coordbillable += billable(row);
      coordquota += quotaunits(row);
    } else if (execution(row.key)) {
      execturns += row.turns;
      execbillable += billable(row);
      execquota += quotaunits(row);
    }
  }
  if (coordturns + execturns + coordbillable + execbillable + coordquota + execquota === 0) {
    const rows = dash.usage.by_model;
    for (const row of rows) {
      coordturns += row.coord_turns ?? 0;
      execturns += row.exec_turns ?? 0;
      coordbillable += row.coord_billable ?? 0;
      execbillable += row.exec_billable ?? 0;
    }
    coordquota = rows.reduce((sum, row) => sum + (row.coord_turns ?? 0) * (row.quota_weight ?? bucketweight(row)), 0);
    execquota = rows.reduce((sum, row) => sum + (row.exec_turns ?? 0) * (row.quota_weight ?? bucketweight(row)), 0);
  }
  if (coordturns + execturns + coordbillable + execbillable + coordquota + execquota === 0) return null;
  return {
    turns: splitmetric(coordturns, execturns),
    billable: splitmetric(coordbillable, execbillable),
    quota: splitmetric(coordquota, execquota),
  };
}

export function originrows(dash: Dashboard): Bucket[] {
  return [...usagebreakdown(dash.usage).origins].sort(
    (a, b) => billable(b) - billable(a) || a.key.localeCompare(b.key),
  );
}

export function relaypct(row: Bucket): number {
  return share((row.zero_tool_turns ?? 0) + (row.one_tool_turns ?? 0), row.turns);
}
