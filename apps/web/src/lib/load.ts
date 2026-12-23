import { empty, type Dashboard, type Harnessinfo, type Snapshot, type WorkshopClient } from "@workshop/client";
import { estimatesize, getrecorder } from "../recorder";

export interface Loaded {
  data: Snapshot;
  harnesses: Harnessinfo[];
  dashboard: Dashboard;
  focus?: { id: string; dashboard: Dashboard };
}

async function pool<T, R>(items: T[], limit: number, run: (item: T) => Promise<R>): Promise<R[]> {
  if (!items.length) return [];
  const results = new Array<R>(items.length);
  let cursor = 0;
  const count = Math.min(Math.max(1, limit), items.length);
  const worker = async () => {
    while (cursor < items.length) {
      const index = cursor++;
      results[index] = await run(items[index]);
    }
  };
  await Promise.all(Array.from({ length: count }, worker));
  return results;
}

function nowms(): number {
  return typeof performance !== "undefined" && typeof performance.now === "function" ? performance.now() : Date.now();
}

export async function load(api: WorkshopClient, previous = empty(), active?: string): Promise<Loaded> {
  const started = nowms();
  const [daemon, { groups }, { templates }, { providers }, { harnesses }, { dashboard }, hint, preferences] =
    await Promise.all([
      api.health(),
      api.listGroups(),
      api.listTemplates(),
      api.listProviders(),
      api.listHarnesses(),
      api.getDashboard(),
      api.getHintConfig().catch(() => null),
      api.getPreferences().catch(() => null),
    ]);
  const focus = active && groups.some((row) => row.id === active) ? active : groups[0]?.id;
  const scoped = focus ? api.getDashboard(focus).catch(() => null) : Promise.resolve(null);
  const [details, scopedboard, secretary, interactions, charter] = await Promise.all([
    pool(groups, 6, (row) =>
      row.id === focus ? api.getGroup(row.id) : api.getGroup(row.id, { turnsLimit: 0, postsLimit: 0 }),
    ),
    scoped,
    api.getSecretaryConfig().catch(() => ({ group_id: null, alert_on_decide: true })),
    api.listInteractions({ limit: 100 }).catch(() => []),
    api.getCharter().catch(() => null),
  ]);
  const rebooted = Boolean(previous.daemon?.boot_id && daemon.boot_id && previous.daemon.boot_id !== daemon.boot_id);
  const nextseq =
    rebooted && typeof daemon.event_seq === "number" && daemon.event_seq < previous.seq
      ? daemon.event_seq
      : Math.max(previous.seq, daemon.event_seq ?? 0);
  const data: Snapshot = {
    ...previous,
    seq: nextseq,
    daemon,
    hint: hint?.hint ?? previous.hint,
    preferences: preferences?.preferences ?? previous.preferences,
    secretary,
    charter: charter?.charter ?? previous.charter,
    harnesses,
    groups: [],
    templates,
    providers,
    projects: [],
    items: [],
    checkouts: [],
    interactions,
    agents: [],
    leases: [],
    posts: [],
    cursors: [],
    materials: [],
    tasks: [],
    history: [],
    output: { ...previous.output },
    tools: { ...previous.tools },
    turns: { ...previous.turns },
    usage: { ...previous.usage },
    retiredcounts: {},
    turnwindows: {},
    postwindows: {},
  };
  for (const row of details) {
    data.groups.push(row.group);
    const retired = row.retired_agent_count ?? row.group.retired_agent_count;
    if (typeof retired === "number") data.retiredcounts[row.group.id] = retired;
    data.agents.push(...row.agents);
    data.leases.push(...row.leases);
    data.posts.push(...row.posts);
    data.cursors.push(...row.cursors);
    data.materials.push(...row.materials);
    data.tasks.push(...row.tasks);
    if (row.group.id === focus) {
      data.postwindows[row.group.id] = {
        oldest: row.posts_oldest_cursor ?? row.posts[0]?.seq ?? null,
        newest: row.posts_newest_cursor ?? row.posts.at(-1)?.seq ?? null,
        hasolder: Boolean(row.posts_has_older),
        hasnewer: false,
        loadingolder: false,
        loadingnewer: false,
        loaded: true,
      };
    }
    for (const turn of row.turns) {
      data.history.push(turn);
      data.turns[turn.lease_id] = turn;
      data.output[turn.lease_id] = turn.output;
      data.tools[turn.lease_id] = turn.tools;
      if (turn.usage.total > 0) data.usage[turn.agent_id] = turn.usage;
    }
  }
  data.history.sort((a, b) => a.started_at.localeCompare(b.started_at));
  const elapsed = Math.round(Math.max(0, nowms() - started));
  getrecorder()?.record("snapshot_fetch", {
    "duration_ms": elapsed,
    bytes: estimatesize(data),
    count: details.length,
    "boot_id": daemon.boot_id,
    "web_version": daemon.web_version ?? undefined,
  });
  return {
    data,
    harnesses,
    dashboard,
    focus: focus && scopedboard ? { id: focus, dashboard: scopedboard.dashboard } : undefined,
  };
}
