import { expect, it } from "vitest";
import { quotavelocity } from "@/dashboard/quota";
import { spendoption } from "@/views/group/charts";
import { trailingcaption, windows } from "@/window/kpi";

const model = {
  key: "codex:model",
  label: "model",
  turns: 1,
  duration_ms: 1,
  usage: { input: 1000, cached: 900, output: 100, total: 1100 },
};

const dashboard = {
  fleet: { total_groups: 0, active_groups: 0, total_agents: 0, streaming_agents: 0, error_agents: 0 },
  usage: {
    total: { input: 0, cached: 0, output: 0, total: 0 },
    cache_hit_rate: 0,
    turns: 0,
    by_harness: [],
    by_model: [],
    by_group: [],
  },
  efficiency: { avg_turn_ms: 0, total_active_ms: 0, avg_task_cycle_ms: 0, tokens_per_settled_task: 0 },
  quality: {
    total_tasks: 0,
    open_tasks: 0,
    settled_tasks: 0,
    first_pass_rate: 0,
    total_repairs: 0,
    failed_turns: 0,
    limited_turns: 0,
    cancelled_turns: 0,
  },
};

it("keeps billable telemetry legible while retaining cached tooltip detail", () => {
  const rich = {
    ...dashboard,
    usage: {
      ...dashboard.usage,
      by_model: [model],
    },
  };
  const billable = spendoption(rich, "tokens", "billable") as any;
  const all = spendoption(rich, "tokens", "all") as any;
  expect(billable.series[1].data).toEqual([0]);
  expect(all.series[1].data).toEqual([900]);
  expect(all.series[1].itemStyle.opacity).toBe(0.28);
  const html = billable.tooltip.formatter([
    { axisValueLabel: "model", seriesName: "Uncached", value: 100, dataIndex: 0, seriesIndex: 0, marker: "" },
    { axisValueLabel: "model", seriesName: "Cached", value: 0, dataIndex: 0, seriesIndex: 1, marker: "" },
    { axisValueLabel: "model", seriesName: "Output", value: 100, dataIndex: 0, seriesIndex: 2, marker: "" },
  ]);
  expect(html).toContain("Uncached 100");
  expect(html).toContain("Cached 900");
  expect(html).toContain("Output 100");
  expect(html).toContain("Cache hit 90%");
});

it("calculates quota velocity from persisted snapshots and labels supported windows", () => {
  const now = Date.now();
  const snapshot = (remaining: number, at: number) => ({
    refreshed_at: new Date(at).toISOString(),
    refreshing: false,
    providers: [
      {
        id: "codex",
        label: "Codex",
        status: "ok" as const,
        updated_at: "",
        buckets: [{ id: "5h", label: "5h", window: "5h", remaining_pct: remaining, used_pct: 100 - remaining }],
      },
    ],
  });
  const velocity = quotavelocity(snapshot(60, now), [snapshot(80, now - 2 * 3600000)]);
  expect(velocity?.burn).toBeCloseTo(10, 0);
  expect(velocity?.runway).toBeCloseTo(6, 0);
  expect(windows.map((item) => item.value)).toEqual(["1h", "6h", "24h", "7d", "all"]);
  expect(trailingcaption("24h")).toContain("historical");
  expect(trailingcaption("1h")).toBe("");
});
