import { afterEach, expect, it, vi } from "vitest";
import {
  WorkshopClient,
  type Bucket,
  type Canarycohort,
  type Canarycomparison,
  type Categorystats,
  type Compactrecoveryoverhead,
  type Dashboard,
  type Humanturnlatency,
  type Stalledgroup,
  type Leadertoolstreakalerts,
  type Operationsmetrics,
  type Stalledturn,
  type Streakbucket,
  type Tieralert,
  type Topstreak,
  type Turnopssummary,
  type Turnstreak,
} from "@/index";

afterEach(() => vi.unstubAllGlobals());

it("parses extended dashboard payload with operations, efficiency, quality, and fleet fields", async () => {
  const stalled: Stalledturn = {
    turn_id: "t-stall",
    group_id: "g1",
    agent_id: "a1",
    agent_name: "Leader",
    role: "leader",
    elapsed_ms: 612000,
    tool_count: 42,
  };
  const streak: Turnstreak = { category: "read", ops: 5, serial_waves: 3, duration_ms: 14000 };
  const summary: Turnopssummary = { total_ops: 5, edit_ops: 0, streaks: [streak] };
  const buckets: Streakbucket[] = ["1", "2-3", "4-6", "7+"].map((bucket, idx) => ({
    bucket,
    streaks: 1,
    ops: idx + 1,
    duration_ms: 1000 * (idx + 1),
    ops_ratio: 0.25,
    duration_ratio: 0.25,
  }));
  const categories: Categorystats[] = [
    {
      category: "read",
      ops: 7,
      duration_ms: 14000,
      streak_ge3_ops: 5,
      streak_ge3_ops_ratio: 0.71,
      streak_ge3_duration_ms: 10000,
      streak_ge3_duration_ratio: 0.71,
      avg_serial_waves: 2.5,
    },
  ];
  const top: Topstreak[] = [{ ...stalled, category: "read", ops: 5, serial_waves: 3, duration_ms: 14000 }];
  const operations: Operationsmetrics = {
    total_ops: 10,
    total_streaks: 4,
    total_duration_ms: 10000,
    ge4_ops_ratio: 0.7,
    ge4_duration_ratio: 0.7,
    avg_serial_waves: 2.5,
    serial_streak_ops_ratio: 0.5,
    buckets,
    by_category: categories,
    top_streaks: top,
  };
  const usage = { input: 1000, output: 200, cached: 500, total: 1200 };
  const bucket = {
    key: "codex",
    label: "codex",
    turns: 4,
    usage,
    duration_ms: 20000,
    completed_turns: 3,
    ended_turns: 4,
    success_rate: 0.75,
  };
  const dashboard: Dashboard = {
    fleet: {
      total_groups: 2,
      active_groups: 1,
      total_agents: 5,
      streaming_agents: 1,
      error_agents: 0,
      live_leases: 1,
      active_agents: 3,
      retired_agents: 2,
      inbox_timeouts: 1,
      stalled_turns: [stalled],
    },
    usage: {
      total: usage,
      cache_hit_rate: 0.5,
      turns: 4,
      by_harness: [bucket],
      by_model: [],
      by_group: [],
      by_role: [],
      by_tier: [],
      avg_tokens_per_step: 120,
    },
    efficiency: {
      avg_turn_ms: 5000,
      total_active_ms: 20000,
      avg_task_cycle_ms: 40000,
      tokens_per_settled_task: 600,
      wall_clock_busy_ms: 12000,
      effective_concurrency: 1.67,
      single_thread_ratio: 0.35,
      avg_exec_ms: 30000,
      avg_settle_lag_ms: 10000,
      p90_task_cycle_ms: 55000,
      leader_direct_edits: 2,
      total_edits: 5,
      leader_edit_ratio: 0.4,
    },
    quality: {
      total_tasks: 3,
      open_tasks: 1,
      settled_tasks: 2,
      first_pass_rate: 0.5,
      total_repairs: 1,
      failed_turns: 0,
      limited_turns: 0,
      cancelled_turns: 0,
      unknown_turns: 1,
      completed_turns: 3,
      wasted_ms: 4000,
      wasted_time_ratio: 0.2,
      wasted_tokens: 300,
    },
    operations,
  };
  const client = new WorkshopClient("https://workshop.perish");
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => Response.json({ dashboard })),
  );
  const res = await client.getDashboard("g1");
  expect(res.dashboard.fleet.active_agents).toBe(3);
  expect(res.dashboard.fleet.stalled_turns?.[0].turn_id).toBe("t-stall");
  expect(res.dashboard.usage.avg_tokens_per_step).toBe(120);
  expect(res.dashboard.efficiency.effective_concurrency).toBe(1.67);
  expect(res.dashboard.quality.unknown_turns).toBe(1);
  expect(res.dashboard.operations?.buckets).toHaveLength(4);
  expect(res.dashboard.operations?.top_streaks[0].serial_waves).toBe(3);
  expect(summary.streaks[0].ops).toBe(5);
});

it("parses lane, lane-tier, and provider dashboard buckets with offload fields", async () => {
  const usage = { input: 2000, output: 500, cached: 400, total: 2500 };
  const ext: Bucket = {
    key: "external_api",
    label: "External API",
    turns: 8,
    usage,
    duration_ms: 16000,
    billable_tokens: 2100,
    settled_tasks: 6,
    first_pass_tasks: 5,
    repair_tasks: 1,
    wasted_tokens: 300,
  };
  const light: Bucket = { ...ext, key: "external_api:light", label: "External API · Light" };
  const provider: Bucket = { ...ext, key: "deepseek", label: "DeepSeek" };
  const payload = {
    dashboard: {
      usage: {
        total: usage,
        cache_hit_rate: 0.2,
        turns: 8,
        by_harness: [],
        by_model: [],
        by_group: [],
        by_lane: [ext],
        by_lane_tier: [light],
        by_provider: [provider],
      },
    },
  };
  const client = new WorkshopClient("https://workshop.perish");
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => Response.json(payload)),
  );
  const res = await client.getDashboard();
  expect(res.dashboard.usage.by_lane?.[0].first_pass_tasks).toBe(5);
  expect(res.dashboard.usage.by_lane_tier?.[0].billable_tokens).toBe(2100);
  expect(res.dashboard.usage.by_provider?.[0].key).toBe("deepseek");
});

it("parses control-plane latency, leader streak, and compact recovery telemetry", async () => {
  const latency: Humanturnlatency = {
    sample_count: 5,
    p50_ms: 42000,
    p90_ms: 150000,
    max_ms: 185000,
    threshold_ms: 120000,
    slow_count: 2,
    slow_turns: [
      {
        turn_id: "t-slow",
        group_id: "g1",
        agent_id: "a1",
        agent_name: "Leader",
        duration_ms: 185000,
        tool_calls: 9,
        started_at: "2026-12-21T08:00:00Z",
      },
    ],
  };
  const streaks: Leadertoolstreakalerts = {
    tool_budget: 6,
    over_budget_turns: 2,
    read_heavy_turns: 1,
    recent: [
      {
        turn_id: "t-leader",
        group_id: "g1",
        agent_id: "a1",
        tool_calls: 9,
        read_calls: 5,
        duration_ms: 45000,
        started_at: "2026-12-21T08:05:00Z",
      },
    ],
  };
  const compact: Compactrecoveryoverhead = {
    compact_count: 2,
    recovery_read_calls: 6,
    total_read_calls: 15,
    recovery_read_ratio: 0.4,
  };
  const payload = {
    dashboard: {
      human_turn_latency: latency,
      leader_tool_streak_alerts: streaks,
      compact_recovery_overhead: compact,
    },
  };
  const client = new WorkshopClient("https://workshop.perish");
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => Response.json(payload)),
  );
  const res = await client.getDashboard("g1", "24h");
  expect(res.dashboard.human_turn_latency?.p90_ms).toBe(150000);
  expect(res.dashboard.human_turn_latency?.slow_turns[0].turn_id).toBe("t-slow");
  expect(res.dashboard.leader_tool_streak_alerts?.over_budget_turns).toBe(2);
  expect(res.dashboard.leader_tool_streak_alerts?.recent[0].read_calls).toBe(5);
  expect(res.dashboard.compact_recovery_overhead?.recovery_read_ratio).toBe(0.4);
});

it("parses canary_comparison and tier_overprovisioning_alerts on dashboard", async () => {
  const canary: Canarycohort = {
    groups: 2,
    settled_tasks: 12,
    first_pass_tasks: 10,
    first_pass_rate: 10 / 12,
    repair_tasks: 2,
    repair_rate: 2 / 12,
    avg_duration_ms: 18000,
    avg_billable_per_task: 4200,
    billable_tokens: 50400,
  };
  const control: Canarycohort = {
    groups: 4,
    settled_tasks: 20,
    first_pass_tasks: 18,
    first_pass_rate: 0.9,
    repair_tasks: 2,
    repair_rate: 0.1,
    avg_duration_ms: 24000,
    avg_billable_per_task: 12600,
    billable_tokens: 252000,
  };
  const comparison: Canarycomparison = { canary, control };
  const alerts: Tieralert[] = [
    {
      kind: "heavy_worker_in_canary",
      group_id: "g-canary",
      group_title: "Canary Ops",
      agent_id: "a-heavy",
      agent_name: "HeavyWorker",
      detail: "Worker spawned on heavy tier inside routing:light-canary group",
    },
  ];
  const client = new WorkshopClient("https://workshop.perish");
  vi.stubGlobal(
    "fetch",
    vi.fn(async () =>
      Response.json({ dashboard: { canary_comparison: comparison, tier_overprovisioning_alerts: alerts } }),
    ),
  );
  const res = await client.getDashboard(undefined, "7d");
  expect(res.dashboard.canary_comparison?.canary.groups).toBe(2);
  expect(res.dashboard.canary_comparison?.control.avg_billable_per_task).toBe(12600);
  expect(res.dashboard.tier_overprovisioning_alerts?.[0].kind).toBe("heavy_worker_in_canary");
  expect(res.dashboard.tier_overprovisioning_alerts?.[0].agent_name).toBe("HeavyWorker");
});

it("sends 1h, 6h, 24h, 7d window queries and omits window for all", async () => {
  const fetcher = vi.fn(async () => Response.json({ dashboard: { usage: { by_role: [] } } }));
  vi.stubGlobal("fetch", fetcher);
  const client = new WorkshopClient("https://workshop.perish");
  for (const win of ["1h", "6h", "24h", "7d", "30d", "all"] as const) {
    await client.getDashboard(undefined, win);
  }
  expect(
    fetcher.mock.calls.map(
      (call) => new URL((call as unknown as [string])[0]).pathname + new URL((call as unknown as [string])[0]).search,
    ),
  ).toEqual([
    "/api/v1/dashboard?window=1h",
    "/api/v1/dashboard?window=6h",
    "/api/v1/dashboard?window=24h",
    "/api/v1/dashboard?window=7d",
    "/api/v1/dashboard?window=30d",
    "/api/v1/dashboard",
  ]);
});

it("parses 4-role by_role buckets for chief, deputy, leader and worker", async () => {
  const usage = { input: 100, output: 20, cached: 10, total: 120 };
  const roles: Bucket[] = ["chief", "deputy", "leader", "worker"].map((role) => ({
    key: role,
    label: role[0].toUpperCase() + role.slice(1),
    turns: 2,
    usage,
    duration_ms: 4000,
  }));
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => Response.json({ dashboard: { usage: { by_role: roles } } })),
  );
  const client = new WorkshopClient("https://workshop.perish");
  const res = await client.getDashboard(undefined, "24h");
  expect(res.dashboard.usage.by_role?.map((row) => row.key)).toEqual(["chief", "deputy", "leader", "worker"]);
});

it("parses stalled_groups with silent_stall and unescalated_blocker entries", async () => {
  const stalled: Stalledgroup[] = [
    {
      group_id: "g-silent",
      group_title: "Nightly CI",
      reason: "silent_stall",
      idle_mins: 95,
      last_leader_seq: 42,
      excerpt: "Waiting for worker",
      fingerprint: "fp-silent",
    },
    {
      group_id: "g-blocked",
      group_title: "Release Hotfix",
      reason: "unescalated_blocker",
      idle_mins: 35,
      last_leader_seq: null,
      excerpt: null,
      fingerprint: "fp-blocked",
    },
  ];
  vi.stubGlobal(
    "fetch",
    vi.fn(async () => Response.json({ dashboard: { stalled_groups: stalled } })),
  );
  const client = new WorkshopClient("https://workshop.perish");
  const res = await client.getDashboard(undefined, "24h");
  expect(res.dashboard.stalled_groups).toEqual(stalled);
});
