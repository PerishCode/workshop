import { empty, type Dashboard, type Harnessinfo, type Snapshot, type WorkshopClient } from "@workshop/client";

export interface Loaded {
  data: Snapshot;
  harnesses: Harnessinfo[];
  dashboard: Dashboard;
  focus?: { id: string; dashboard: Dashboard };
}

export async function load(api: WorkshopClient, previous = empty(), active?: string): Promise<Loaded> {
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
  const scoped = focus ? api.getDashboard(focus).catch(() => null) : null;
  const [details, scopedboard] = await Promise.all([
    Promise.all(
      groups.map((row) =>
        row.id === focus ? api.getGroup(row.id) : api.getGroup(row.id, { turnsLimit: 0, postsLimit: 0 }),
      ),
    ),
    scoped,
  ]);
  const secretary = await api.getSecretaryConfig().catch(() => ({ group_id: null, alert_on_decide: true }));
  const interactions = await api.listInteractions({ limit: 100 }).catch(() => []);
  const charter = await api.getCharter().catch(() => null);
  const data: Snapshot = {
    ...previous,
    seq: Math.max(previous.seq, daemon.event_seq ?? 0),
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
    turnwindows: {},
    postwindows: {},
  };
  for (const row of details) {
    data.groups.push(row.group);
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
  return {
    data,
    harnesses,
    dashboard,
    focus: focus && scopedboard ? { id: focus, dashboard: scopedboard.dashboard } : undefined,
  };
}
