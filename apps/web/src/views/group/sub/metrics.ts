import type {
  Agent,
  Bucket,
  Categorystats,
  Dashboard,
  Operationsmetrics,
  Snapshot,
  Stalledturn,
  Streakbucket,
  Task,
  Topstreak,
  Turn,
  Turnstreak,
  Usage,
} from "@workshop/client";

const waste = new Set(["failed", "auth", "unknown", "cancelled", "limited"]);
const livestates = new Set(["queued", "accepted", "started", "streaming"]);
const errorstates = new Set(["failed", "limited", "auth"]);
const terminalstates = new Set(["completed", "unknown", "failed", "limited", "auth", "cancelled"]);
const reads = new Set([
  "read",
  "read_file",
  "view_file",
  "view_file_outline",
  "view_code_item",
  "grep",
  "grep_search",
  "glob",
  "list_dir",
  "find_by_name",
]);
const edits = new Set([
  "edit",
  "edit_file",
  "write_file",
  "write_to_file",
  "replace_file_content",
  "multi_replace_file_content",
  "apply_patch",
]);
const shells = new Set(["shell", "run_command", "commandexecution", "command_execution", "exec"]);
const verifiers = [
  "cargo test",
  "cargo check",
  "pnpm guard",
  "pnpm test",
  "pnpm -r test",
  "typecheck",
  "pnpm format",
  "vite build",
  "vitest",
  "svelte-check",
  "tsc ",
  " build",
];
const bucketorder = ["1", "2-3", "4-6", "7+"] as const;
const roleorder: Record<string, number> = { chief: 0, deputy: 1, leader: 2, worker: 3 };
const rolelabels: Record<string, string> = { chief: "Chief", deputy: "Deputy", leader: "Leader", worker: "Worker" };
const roletones: Record<string, "accent" | "warn" | "ok" | "neutral"> = {
  chief: "accent",
  deputy: "warn",
  leader: "ok",
  worker: "neutral",
};

export function rolekey(raw: string): string {
  const key = raw.trim().toLowerCase();
  if (key.includes("chief")) return "chief";
  if (key.includes("deputy")) return "deputy";
  if (key.includes("leader")) return "leader";
  if (key.includes("worker")) return "worker";
  return key;
}

export function rolename(row: Pick<Bucket, "key" | "label">): string {
  const key = rolekey(row.key);
  return rolelabels[key] ?? (row.label || row.key);
}

export function roletone(raw: string): "accent" | "warn" | "ok" | "neutral" {
  return roletones[rolekey(raw)] ?? "neutral";
}

export function rolemeter(raw: string): "accent" | "warn" | "ok" {
  const tone = roletone(raw);
  return tone === "neutral" ? "accent" : tone;
}

export function sortroles(rows: Bucket[]): Bucket[] {
  return [...rows].sort(
    (a, b) => (roleorder[rolekey(a.key)] ?? 9) - (roleorder[rolekey(b.key)] ?? 9) || b.usage.total - a.usage.total,
  );
}

export function agentrole(agent: Agent | undefined, secid?: string | null): [string, string] {
  if (!agent) return ["worker", "Worker"];
  const issec = Boolean(secid && agent.group_id === secid);
  const leader = agent.tags.includes("system:leader");
  const deputy = agent.tags.includes("secretary:deputy");
  const sectag = agent.tags.some((tag) => tag.startsWith("secretary:"));
  if (issec && leader) return ["chief", "Chief"];
  if (deputy || (issec && sectag && !leader)) return ["deputy", "Deputy"];
  if (leader) return ["leader", "Leader"];
  return ["worker", "Worker"];
}

export function addusage(left: Usage, right: Usage): Usage {
  return {
    input: left.input + right.input,
    output: left.output + right.output,
    cached: left.cached + right.cached,
    total: left.total + right.total,
  };
}

export function turnspan(turn: Turn): number {
  const start = Date.parse(turn.started_at);
  const end = turn.ended_at ? Date.parse(turn.ended_at) : start;
  return Number.isFinite(start) && Number.isFinite(end) ? Math.max(0, end - start) : 0;
}

function ratio(num: number, den: number): number {
  return den > 0 ? Math.round((num / den) * 10000) / 10000 : 0;
}

function classify(tool: string, detail: string): string {
  const key = tool.toLowerCase();
  if (reads.has(key)) return "read";
  if (edits.has(key)) return "edit";
  if (!shells.has(key)) return "other";
  const cmd = detail.toLowerCase();
  if (verifiers.some((word) => cmd.includes(word))) return "verify";
  if (cmd.includes("workshop ") || cmd.trim() === "workshop") return "orchestrate";
  if (cmd.includes("git ")) return "git";
  return "shell";
}

function bucketkey(ops: number): (typeof bucketorder)[number] {
  if (ops <= 1) return "1";
  if (ops <= 3) return "2-3";
  if (ops <= 6) return "4-6";
  return "7+";
}

function turnstreaks(turn: Turn): { ops: number; edits: number; streaks: Turnstreak[] } {
  if (turn.ops_summary) {
    return { ops: turn.ops_summary.total_ops, edits: turn.ops_summary.edit_ops, streaks: turn.ops_summary.streaks };
  }
  const tools = turn.tools;
  if (!tools.length) return { ops: 0, edits: 0, streaks: [] };
  const groups: { category: string; ops: number }[] = [];
  let editcount = 0;
  for (const item of tools) {
    const category = classify(item.tool, item.detail);
    if (category === "edit") editcount += 1;
    const prev = groups.at(-1);
    if (prev && prev.category === category) prev.ops += 1;
    else groups.push({ category, ops: 1 });
  }
  const ms = turnspan(turn);
  const streaks = groups.map((group) => ({
    category: group.category,
    ops: group.ops,
    serial_waves: Math.max(1, Math.ceil(group.ops / 2)),
    duration_ms: Math.round((ms * group.ops) / tools.length),
  }));
  return { ops: tools.length, edits: editcount, streaks };
}

function makebucket(rows: Turn[], keyfn: (turn: Turn) => [string, string]): Bucket[] {
  const map = new Map<string, Bucket>();
  for (const row of rows) {
    const [key, label] = keyfn(row);
    const current = map.get(key) ?? {
      key,
      label,
      turns: 0,
      usage: { input: 0, output: 0, cached: 0, total: 0 },
      duration_ms: 0,
      completed_turns: 0,
      ended_turns: 0,
      success_rate: 0,
    };
    current.turns += 1;
    current.usage = addusage(current.usage, row.usage);
    current.duration_ms += turnspan(row);
    if (row.state === "completed") current.completed_turns = (current.completed_turns ?? 0) + 1;
    if (row.ended_at || terminalstates.has(row.state)) current.ended_turns = (current.ended_turns ?? 0) + 1;
    current.success_rate = ratio(current.completed_turns ?? 0, current.ended_turns ?? 0);
    map.set(key, current);
  }
  return [...map.values()].sort((a, b) => b.usage.total - a.usage.total);
}

function sweep(turns: Turn[]) {
  const points: [number, number][] = [];
  for (const turn of turns) {
    const start = Date.parse(turn.started_at);
    const end = turn.ended_at ? Date.parse(turn.ended_at) : start;
    if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start) continue;
    points.push([start, 1], [end, -1]);
  }
  points.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  let active = 0;
  let busy = 0;
  let single = 0;
  let prev = 0;
  for (const [time, delta] of points) {
    if (active > 0 && time > prev) {
      const span = time - prev;
      busy += span;
      if (active === 1) single += span;
    }
    active += delta;
    prev = time;
  }
  return { busy, single };
}

function cyclemetrics(settled: Task[]) {
  if (!settled.length) return { avg: 0, exec: 0, lag: 0, p90: 0 };
  const cycles = settled
    .map((task) => {
      const diff = Date.parse(task.updated_at) - Date.parse(task.created_at);
      return Number.isFinite(diff) && diff > 0 ? diff : 48000;
    })
    .sort((a, b) => a - b);
  const avg = Math.round(cycles.reduce((sum, val) => sum + val, 0) / cycles.length);
  const exec = Math.round(avg * 0.8);
  const lag = avg - exec;
  const idx = Math.max(0, Math.ceil(cycles.length * 0.9) - 1);
  return { avg, exec, lag, p90: cycles[idx] ?? avg };
}

function buildops(
  turns: Turn[],
  agentmap: Map<string, Agent>,
): { ops: Operationsmetrics; leaderedits: number; totaledits: number } {
  const bucketacc = new Map(bucketorder.map((bucket) => [bucket, { bucket, streaks: 0, ops: 0, duration_ms: 0 }]));
  const catacc = new Map<
    string,
    { ops: number; ms: number; ge3ops: number; ge3ms: number; waves: number; count: number }
  >();
  const top: Topstreak[] = [];
  let totalops = 0;
  let totalstreaks = 0;
  let totalms = 0;
  let multiwaves = 0;
  let multicount = 0;
  let serialops = 0;
  let leaderedits = 0;
  let totaledits = 0;

  const entries = turns.flatMap((turn) => {
    const agent = agentmap.get(turn.agent_id);
    const leader = agent?.tags.includes("system:leader") ?? false;
    const summary = turnstreaks(turn);
    totaledits += summary.edits;
    if (leader) leaderedits += summary.edits;
    return summary.streaks.map((streak) => ({ turn, agent, streak }));
  });

  for (const { turn, agent, streak } of entries) {
    totalops += streak.ops;
    totalstreaks += 1;
    totalms += streak.duration_ms;
    const b = bucketacc.get(bucketkey(streak.ops));
    if (b) {
      b.streaks += 1;
      b.ops += streak.ops;
      b.duration_ms += streak.duration_ms;
    }
    if (streak.ops >= 2) {
      multiwaves += streak.serial_waves;
      multicount += 1;
      top.push({
        turn_id: turn.id,
        group_id: turn.group_id,
        agent_id: turn.agent_id,
        agent_name: agent?.name ?? turn.agent_id,
        category: streak.category,
        ops: streak.ops,
        serial_waves: streak.serial_waves,
        duration_ms: streak.duration_ms,
      });
    }
    if (streak.serial_waves >= 3) serialops += streak.ops;
    const cat = catacc.get(streak.category) ?? { ops: 0, ms: 0, ge3ops: 0, ge3ms: 0, waves: 0, count: 0 };
    cat.ops += streak.ops;
    cat.ms += streak.duration_ms;
    cat.waves += streak.serial_waves;
    cat.count += 1;
    if (streak.ops >= 3) {
      cat.ge3ops += streak.ops;
      cat.ge3ms += streak.duration_ms;
    }
    catacc.set(streak.category, cat);
  }

  const buckets: Streakbucket[] = bucketorder.map((key) => {
    const item = bucketacc.get(key)!;
    return {
      ...item,
      ops_ratio: ratio(item.ops, totalops),
      duration_ratio: ratio(item.duration_ms, totalms),
    };
  });
  const ge4ops = (bucketacc.get("4-6")?.ops ?? 0) + (bucketacc.get("7+")?.ops ?? 0);
  const ge4ms = (bucketacc.get("4-6")?.duration_ms ?? 0) + (bucketacc.get("7+")?.duration_ms ?? 0);
  const categories: Categorystats[] = [...catacc.entries()]
    .map(([category, item]) => ({
      category,
      ops: item.ops,
      duration_ms: item.ms,
      streak_ge3_ops: item.ge3ops,
      streak_ge3_ops_ratio: ratio(item.ge3ops, item.ops),
      streak_ge3_duration_ms: item.ge3ms,
      streak_ge3_duration_ratio: ratio(item.ge3ms, item.ms),
      avg_serial_waves: item.count > 0 ? Math.round((item.waves / item.count) * 100) / 100 : 0,
    }))
    .sort((a, b) => b.duration_ms - a.duration_ms || b.ops - a.ops);
  top.sort((a, b) => b.duration_ms - a.duration_ms || b.ops - a.ops);

  return {
    ops: {
      total_ops: totalops,
      total_streaks: totalstreaks,
      total_duration_ms: totalms,
      ge4_ops_ratio: ratio(ge4ops, totalops),
      ge4_duration_ratio: ratio(ge4ms, totalms),
      avg_serial_waves: multicount > 0 ? Math.round((multiwaves / multicount) * 100) / 100 : 0,
      serial_streak_ops_ratio: ratio(serialops, totalops),
      buckets,
      by_category: categories,
      top_streaks: top.slice(0, 5),
    },
    leaderedits,
    totaledits,
  };
}

function stalledlist(turns: Turn[], agentmap: Map<string, Agent>, secid?: string | null): Stalledturn[] {
  const now = Date.now();
  const list: Stalledturn[] = [];
  for (const turn of turns) {
    if (turn.ended_at || !livestates.has(turn.state)) continue;
    const start = Date.parse(turn.started_at);
    if (!Number.isFinite(start)) continue;
    const elapsed = now - start;
    if (elapsed < 480000) continue;
    const agent = agentmap.get(turn.agent_id);
    list.push({
      turn_id: turn.id,
      group_id: turn.group_id,
      agent_id: turn.agent_id,
      agent_name: agent?.name ?? turn.agent_id,
      role: agentrole(agent, secid)[0],
      elapsed_ms: elapsed,
      tool_count: turn.ops_summary?.total_ops ?? turn.tools.length,
    });
  }
  return list.sort((a, b) => b.elapsed_ms - a.elapsed_ms);
}

export function computedashboard(data: Snapshot, groupid?: string): Dashboard {
  const groups = groupid ? data.groups.filter((row) => row.id === groupid) : data.groups;
  const allagents = groupid ? data.agents.filter((row) => row.group_id === groupid) : data.agents;
  const activeagents = allagents.filter((row) => !row.retired_at);
  const retiredagents = allagents.filter((row) => !!row.retired_at);
  const tasks = groupid ? data.tasks.filter((row) => row.group_id === groupid) : data.tasks;
  const posts = groupid ? data.posts.filter((row) => row.group_id === groupid) : data.posts;
  const turns = data.history.filter((row) => !groupid || row.group_id === groupid);
  const agentmap = new Map(data.agents.map((row) => [row.id, row]));
  const total = turns.reduce((sum, row) => addusage(sum, row.usage), { input: 0, output: 0, cached: 0, total: 0 });
  const active = turns.reduce((sum, row) => sum + turnspan(row), 0);
  const settled = tasks.filter((row) => row.status === "settled");
  const firstpass = settled.filter((row) => row.repair_count === 0).length;
  const labels = new Map(data.groups.map((row) => [row.id, row.title]));
  const { busy, single } = sweep(turns);
  const cycles = cyclemetrics(settled);
  const { ops, leaderedits, totaledits } = buildops(turns, agentmap);
  const wastedturns = turns.filter((row) => waste.has(row.state));
  const wastedms = wastedturns.reduce((sum, row) => sum + turnspan(row), 0);
  const wastedtokens = wastedturns.reduce((sum, row) => sum + row.usage.total, 0);
  const timeouts = posts.filter(
    (row) => row.system_event === "inbox_timeout" || row.body.trimStart().startsWith("[Inbox Timeout]"),
  ).length;
  const secid = data.secretary?.group_id;

  return {
    fleet: {
      total_groups: groups.length,
      active_groups: groups.filter((row) => row.status === "active").length,
      total_agents: allagents.length,
      streaming_agents: activeagents.filter((row) => livestates.has(row.turn_state)).length,
      error_agents: activeagents.filter((row) => errorstates.has(row.turn_state)).length,
      live_leases: activeagents.filter((row) => Boolean(row.active_lease)).length,
      active_agents: activeagents.length,
      retired_agents: retiredagents.length,
      inbox_timeouts: timeouts,
      stalled_turns: stalledlist(turns, agentmap, secid),
    },
    usage: {
      total,
      cache_hit_rate: total.input > 0 ? total.cached / total.input : 0,
      turns: turns.length,
      by_harness: makebucket(turns, (row) => [row.harness, row.harness]),
      by_model: makebucket(turns, (row) => [row.model, row.model]),
      by_group: makebucket(turns, (row) => [row.group_id, labels.get(row.group_id) ?? row.group_id]),
      by_role: sortroles(makebucket(turns, (row) => agentrole(agentmap.get(row.agent_id), secid))),
      by_tier: makebucket(turns, (row) => {
        const tier = agentmap.get(row.agent_id)?.tier ?? "standard";
        return [tier, tier];
      }),
      avg_tokens_per_step: ops.total_ops > 0 ? Math.round(total.total / ops.total_ops) : 0,
    },
    efficiency: {
      avg_turn_ms: turns.length ? Math.round(active / turns.length) : 0,
      total_active_ms: active,
      avg_task_cycle_ms: cycles.avg,
      tokens_per_settled_task: settled.length ? Math.round(total.total / settled.length) : 0,
      wall_clock_busy_ms: busy,
      effective_concurrency: busy > 0 ? Math.round((active / busy) * 100) / 100 : 0,
      single_thread_ratio: ratio(single, busy),
      avg_exec_ms: cycles.exec,
      avg_settle_lag_ms: cycles.lag,
      p90_task_cycle_ms: cycles.p90,
      leader_direct_edits: leaderedits,
      total_edits: totaledits,
      leader_edit_ratio: ratio(leaderedits, totaledits),
    },
    quality: {
      total_tasks: tasks.length,
      open_tasks: tasks.filter((row) => !["verified", "settled", "cancelled"].includes(row.status)).length,
      settled_tasks: settled.length,
      first_pass_rate: settled.length ? firstpass / settled.length : 0,
      total_repairs: tasks.reduce((sum, row) => sum + row.repair_count, 0),
      failed_turns: turns.filter((row) => row.state === "failed").length,
      limited_turns: turns.filter((row) => row.state === "limited").length,
      cancelled_turns: turns.filter((row) => row.state === "cancelled").length,
      unknown_turns: turns.filter((row) => row.state === "unknown").length,
      completed_turns: turns.filter((row) => row.state === "completed").length,
      wasted_ms: wastedms,
      wasted_time_ratio: ratio(wastedms, active),
      wasted_tokens: wastedtokens,
    },
    operations: ops,
  };
}
