import { expect, it } from "vitest";
import {
  effectiveweight,
  exactquota,
  originrows,
  quotaunits,
  relaypct,
  rolesplit,
  usagebreakdown,
} from "@/dashboard/telemetry";
import { groupoption } from "@/views/group/charts";
import { percent } from "@/lib/format";

const usage = {
  total: { input: 0, cached: 0, output: 0, total: 0 },
  cache_hit_rate: 0,
  turns: 0,
  by_harness: [],
  by_model: [],
  by_group: [],
};

const dash = (extra: object) => ({
  fleet: { total_groups: 0, active_groups: 0, total_agents: 0, streaming_agents: 0, error_agents: 0 },
  usage: { ...usage, ...extra },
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
});

const bucket = (key: string, turns: number, input: number, cached: number, output: number, extra = {}) => ({
  key,
  label: key,
  turns,
  usage: { input, cached, output, total: input + output },
  duration_ms: 1,
  ...extra,
});

it("reads nested and top-level breakdowns and tolerates old payloads", () => {
  const role = bucket("leader", 2, 100, 50, 20);
  const origin = bucket("board", 1, 20, 0, 10);
  expect(
    usagebreakdown(dash({ breakdown: { by_role: [role], coordination_by_origin: [origin] } }).usage).roles,
  ).toEqual([role]);
  expect(usagebreakdown(dash({ by_role: [role], coordination_by_origin: [origin] }).usage).origins).toEqual([origin]);
  expect(usagebreakdown(dash({}).usage)).toEqual({ roles: [], origins: [] });
});

it("calculates coordination and execution shares for all three metrics", () => {
  const value = dash({
    by_role: [bucket("leader", 2, 100, 0, 50), bucket("leaf_worker", 8, 200, 100, 100)],
  });
  const split = rolesplit(value)!;
  expect(split.turns.coordinationpct).toBe(20);
  expect(split.billable.coordinationpct).toBeCloseTo((150 / 350) * 100);
  expect(split.quota.coordinationpct).toBeCloseTo((150 / 350) * 100);
});

it("sorts origins by billable tokens and computes relay share", () => {
  const low = bucket("timer", 4, 100, 50, 10, { zero_tool_turns: 1, one_tool_turns: 1 });
  const high = bucket("board", 2, 200, 0, 100, { zero_tool_turns: 1, one_tool_turns: 0 });
  const rows = originrows(dash({ coordination_by_origin: [low, high] }));
  expect(rows.map((row) => row.key)).toEqual(["board", "timer"]);
  expect(relaypct(rows[0])).toBe(50);
});

it("uses exact quota units and effective weights per group", () => {
  const first = bucket("alpha", 2, 100, 0, 100, { weighted_quota_units: 440, effective_weight: 2.2 });
  const second = bucket("beta", 3, 100, 0, 100, { weighted_quota_units: 1520 });
  const value = dash({ by_group: [first, second], exact_quota_units: 1960 });
  expect(quotaunits(first)).toBe(440);
  expect(effectiveweight(first)).toBe(2.2);
  expect(exactquota(value.usage)).toBe(1960);
  const option = groupoption(value, "quota") as any;
  expect(option.series[0].data[0]).toBeCloseTo(760);
  expect(option.series[0].data[1]).toBeCloseTo(220);
});

it("falls back to backend-compatible task and fleet fields", () => {
  const value = dash({ by_group: [bucket("alpha", 2, 100, 0, 100)] });
  expect(exactquota(value.usage)).toBe(1600);
  expect(effectiveweight(value.usage.by_group[0])).toBe(8);
  expect(value.quality.open_tasks).toBe(0);
});

it("formats distinct model and token mix percentage shares", () => {
  const rows = [bucket("first", 2, 100, 50, 20), bucket("second", 8, 300, 100, 100), bucket("third", 4, 200, 20, 80)];
  const billabletotal = rows.reduce((sum, row) => sum + row.usage.input - row.usage.cached + row.usage.output, 0);
  const total = rows.reduce((sum, row) => sum + row.usage.total, 0);
  const shares = rows.map((row) => percent((row.usage.input - row.usage.cached + row.usage.output) / billabletotal));
  expect(shares).toEqual(["11%", "48%", "41%"]);
  expect(percent(billabletotal / total)).toBe("79%");
});
