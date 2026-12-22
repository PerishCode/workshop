import type { Dashboardwindow, Usagemetrics } from "@workshop/client";

export const windows: Array<{ label: string; value: Dashboardwindow }> = [
  { label: "24h", value: "24h" },
  { label: "7d", value: "7d" },
  { label: "30d", value: "30d" },
  { label: "All", value: "all" },
];

export function uncached(usage: Usagemetrics) {
  if (typeof usage.uncached_input === "number") return usage.uncached_input;
  return Math.max(0, usage.total.input - usage.total.cached);
}

export function billable(usage: Usagemetrics) {
  if (typeof usage.billable_tokens === "number") return usage.billable_tokens;
  return uncached(usage) + usage.total.output;
}

export function maxcontext(usage: Usagemetrics) {
  return usage.max_context_tokens ?? 0;
}

export function windowlabel(value?: Dashboardwindow) {
  return windows.find((row) => row.value === (value ?? "all"))?.label ?? "All";
}
