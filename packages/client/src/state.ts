import type { Detail } from "./http";
import type { Checkout, Item, Project, Projectbundle } from "./project";
import type { Charter, Secretaryconfig } from "./request";
import type { Provider } from "./provider";
import type { Interaction } from "./task";
import type {
  Agent,
  Cursor,
  Daemonstatus,
  Envelope,
  Group,
  Harnessinfo,
  Hintconfig,
  Lease,
  Post,
  Postpage,
  Preferences,
  Template,
  Tooltrace,
  Turn,
  Turnpage,
  Usage,
  Window,
} from "./types";

export interface Snapshot extends Omit<Detail, "group" | "turns"> {
  seq: number;
  daemon?: Daemonstatus;
  hint?: Hintconfig;
  preferences?: Preferences;
  secretary?: Secretaryconfig;
  charter?: Charter;
  harnesses?: Harnessinfo[];
  groups: Group[];
  templates: Template[];
  providers: Provider[];
  projects: Project[];
  items: Item[];
  checkouts: Checkout[];
  interactions: Interaction[];
  leases: Lease[];
  cursors: Cursor[];
  history: Turn[];
  output: Record<string, string>;
  tools: Record<string, Tooltrace[]>;
  turns: Record<string, Turn>;
  usage: Record<string, Usage>;
  workspaces: Record<string, number>;
  turnwindows: Record<string, Window>;
  postwindows: Record<string, Window>;
}

export function emptywindow(): Window {
  return {
    oldest: null,
    newest: null,
    hasolder: false,
    hasnewer: false,
    loadingolder: false,
    loadingnewer: false,
    loaded: false,
  };
}

export function empty(): Snapshot {
  return {
    seq: 0,
    groups: [],
    templates: [],
    providers: [],
    projects: [],
    items: [],
    checkouts: [],
    interactions: [],
    agents: [],
    leases: [],
    posts: [],
    cursors: [],
    materials: [],
    tasks: [],
    history: [],
    output: {},
    tools: {},
    turns: {},
    usage: {},
    workspaces: {},
    turnwindows: {},
    postwindows: {},
    secretary: { group_id: null, alert_on_decide: true },
  };
}

function put<T extends { id: string }>(rows: T[], row: T) {
  const index = rows.findIndex((item) => item.id === row.id);
  return index < 0 ? [...rows, row] : rows.with(index, row);
}

export function sortgroups(groups: Group[]) {
  return [...groups].sort((left, right) => {
    const a = left.sort_order ?? Number.MAX_SAFE_INTEGER;
    const b = right.sort_order ?? Number.MAX_SAFE_INTEGER;
    if (a !== b) return a - b;
    return left.created_at.localeCompare(right.created_at);
  });
}

export function reordergroups(groups: Group[], ids: string[]) {
  const rank = new Map(ids.map((id, index) => [id, index]));
  return [...groups]
    .map((group) => {
      const next = rank.get(group.id);
      return next === undefined ? group : { ...group, sort_order: next };
    })
    .sort((left, right) => {
      const a = rank.get(left.id) ?? left.sort_order ?? Number.MAX_SAFE_INTEGER;
      const b = rank.get(right.id) ?? right.sort_order ?? Number.MAX_SAFE_INTEGER;
      return a - b;
    });
}

function putturn(rows: Turn[], row: Turn) {
  return put(rows, row).sort((a, b) => a.started_at.localeCompare(b.started_at));
}

export function mergeturn(prev: Turn | undefined, incoming: Turn): Turn {
  if (!prev) return incoming;
  const output = (incoming.output ?? "").length >= (prev.output ?? "").length ? (incoming.output ?? "") : prev.output;
  const tools = (incoming.tools ?? []).length >= (prev.tools ?? []).length ? (incoming.tools ?? []) : prev.tools;
  return {
    ...incoming,
    prompt: incoming.prompt || prev.prompt || "",
    output,
    tools,
  };
}

export function mergeturns(rows: Turn[], incoming: Turn[], prepend = false): Turn[] {
  const map = new Map<string, Turn>();
  for (const row of incoming) map.set(row.id, row);
  const updated = rows.map((row) => {
    const next = map.get(row.id);
    if (!next) return row;
    map.delete(row.id);
    return mergeturn(row, next);
  });
  const fresh = incoming.filter((row) => map.has(row.id));
  const combined = prepend ? [...fresh, ...updated] : [...updated, ...fresh];
  return combined.sort((a, b) => a.started_at.localeCompare(b.started_at));
}

export function mergeposts(rows: Post[], incoming: Post[]): Post[] {
  let next = rows;
  for (const row of incoming) next = put(next, row);
  return next.sort((a, b) => a.seq - b.seq);
}

export type Pagemode = "init" | "older" | "newer";

export function setturnloading(snapshot: Snapshot, agent: string, mode: Pagemode, busy: boolean): Snapshot {
  const cur = snapshot.turnwindows[agent] ?? emptywindow();
  const next = mode === "newer" ? { ...cur, loadingnewer: busy } : { ...cur, loadingolder: busy };
  return { ...snapshot, turnwindows: { ...snapshot.turnwindows, [agent]: next } };
}

export function setpostloading(snapshot: Snapshot, group: string, mode: Pagemode, busy: boolean): Snapshot {
  const cur = snapshot.postwindows[group] ?? emptywindow();
  const next = mode === "newer" ? { ...cur, loadingnewer: busy } : { ...cur, loadingolder: busy };
  return { ...snapshot, postwindows: { ...snapshot.postwindows, [group]: next } };
}

export function clearloading(snapshot: Snapshot): Snapshot {
  let changed = false;
  const turnwindows: Record<string, Window> = {};
  for (const [key, win] of Object.entries(snapshot.turnwindows)) {
    if (win.loadingolder || win.loadingnewer) {
      changed = true;
      turnwindows[key] = { ...win, loadingolder: false, loadingnewer: false };
    } else {
      turnwindows[key] = win;
    }
  }
  const postwindows: Record<string, Window> = {};
  for (const [key, win] of Object.entries(snapshot.postwindows)) {
    if (win.loadingolder || win.loadingnewer) {
      changed = true;
      postwindows[key] = { ...win, loadingolder: false, loadingnewer: false };
    } else {
      postwindows[key] = win;
    }
  }
  return changed ? { ...snapshot, turnwindows, postwindows } : snapshot;
}

function nextwindow(
  cur: Window,
  oldest: number | null,
  newest: number | null,
  older: boolean,
  newer: boolean,
  mode: Pagemode,
): Window {
  if (mode === "init") {
    return {
      oldest,
      newest,
      hasolder: older,
      hasnewer: newer,
      loadingolder: false,
      loadingnewer: false,
      loaded: true,
    };
  }
  if (mode === "older") {
    return {
      ...cur,
      oldest: oldest ?? cur.oldest,
      newest: cur.newest ?? newest,
      hasolder: older,
      loadingolder: false,
      loaded: true,
    };
  }
  return {
    ...cur,
    oldest: cur.oldest ?? oldest,
    newest: newest ?? cur.newest,
    hasnewer: newer,
    loadingnewer: false,
    loaded: true,
  };
}

export function applyturnpage(snapshot: Snapshot, agent: string, page: Turnpage, mode: Pagemode): Snapshot {
  const history = mergeturns(snapshot.history, page.turns, mode === "older");
  const turns = { ...snapshot.turns };
  const output = { ...snapshot.output };
  const tools = { ...snapshot.tools };
  const usage = { ...snapshot.usage };
  for (const row of page.turns) {
    const existing = turns[row.lease_id];
    if (!existing || existing.id === row.id) {
      const merged = mergeturn(existing, row);
      turns[row.lease_id] = merged;
      output[row.lease_id] = merged.output;
      tools[row.lease_id] = merged.tools;
    }
    if (!usage[row.agent_id] && row.usage.total > 0) usage[row.agent_id] = row.usage;
  }
  const cur = snapshot.turnwindows[agent] ?? emptywindow();
  const win = nextwindow(cur, page.oldest_cursor, page.newest_cursor, page.has_older, page.has_newer, mode);
  return {
    ...snapshot,
    history,
    turns,
    output,
    tools,
    usage,
    turnwindows: { ...snapshot.turnwindows, [agent]: win },
  };
}

export function applypostpage(snapshot: Snapshot, group: string, page: Postpage, mode: Pagemode): Snapshot {
  const posts = mergeposts(snapshot.posts, page.posts);
  const cur = snapshot.postwindows[group] ?? emptywindow();
  const win = nextwindow(cur, page.oldest_cursor, page.newest_cursor, page.has_older, page.has_newer, mode);
  return {
    ...snapshot,
    posts,
    postwindows: { ...snapshot.postwindows, [group]: win },
  };
}

export function applyproject(snapshot: Snapshot, bundle: Projectbundle): Snapshot {
  const group = bundle.project.group_id;
  return {
    ...snapshot,
    projects: put(snapshot.projects, bundle.project),
    items: [...snapshot.items.filter((row) => row.group_id !== group), ...bundle.items],
    checkouts: [...snapshot.checkouts.filter((row) => row.group_id !== group), ...bundle.checkouts],
  };
}

function patchturn(next: Snapshot, id: string, change: (turn: Turn) => Turn) {
  const current = next.turns[id];
  if (!current) return;
  const updated = change(current);
  next.turns = { ...next.turns, [id]: updated };
  next.history = putturn(next.history, updated);
}

function putcursor(rows: Cursor[], row: Cursor) {
  const index = rows.findIndex((item) => item.agent_id === row.agent_id);
  return index < 0 ? [...rows, row] : rows.with(index, row);
}

function freshdaemon(current: Daemonstatus | undefined, incoming: Daemonstatus) {
  if (!current || incoming.boot_id === current.boot_id) return true;
  const prev = Date.parse(current.started_at);
  const next = Date.parse(incoming.started_at);
  if (!Number.isNaN(prev) && !Number.isNaN(next)) return next >= prev;
  return incoming.started_at >= current.started_at;
}

function advancepost(win: Window | undefined, seq: number): Window | undefined {
  if (!win || win.hasnewer) return win;
  if (win.newest !== null && seq > win.newest + 1) return { ...win, hasnewer: true };
  return {
    ...win,
    oldest: win.oldest ?? seq,
    newest: Math.max(win.newest ?? seq, seq),
    loaded: true,
  };
}

function apply(snapshot: Snapshot, event: Envelope): Snapshot {
  if (event.seq <= snapshot.seq) return snapshot;
  const next = { ...snapshot, seq: event.seq };
  const { type, data } = event.payload;
  function edit(id: string, change: (agent: Agent) => Agent) {
    next.agents = next.agents.map((agent) => (agent.id === id ? change(agent) : agent));
  }

  switch (type) {
    case "charter_changed":
      next.charter = data;
      break;
    case "preferences_changed":
      next.preferences = data;
      break;
    case "group_changed":
      next.groups = sortgroups(put(next.groups, data));
      break;
    case "groups_reordered":
      next.groups = sortgroups(data.groups);
      break;
    case "hint_config_changed":
      next.hint = data;
      break;
    case "secretary_config_changed":
      next.secretary = data;
      break;
    case "dispatch_changed":
    case "wake_changed":
      break;
    case "template_changed":
      next.templates = put(next.templates, data);
      break;
    case "template_deleted":
      next.templates = next.templates.filter((item) => item.id !== data.template_id);
      break;
    case "provider_changed":
      next.providers = put(next.providers, data);
      break;
    case "provider_deleted":
      next.providers = next.providers.filter((item) => item.id !== data.provider_id);
      break;
    case "agent_changed":
      next.agents = put(next.agents, data);
      break;
    case "lease_changed":
      next.leases = put(next.leases, data);
      edit(data.agent_id, (agent) => {
        if (data.active) return { ...agent, active_lease: data.id, harness: data.harness, model: data.model };
        return agent.active_lease === data.id ? { ...agent, active_lease: null } : agent;
      });
      break;
    case "turn_delta": {
      const id = data.lease_id;
      const text = (next.output[id] ?? "") + data.delta;
      next.output = { ...next.output, [id]: text };
      patchturn(next, id, (turn) => ({ ...turn, output: turn.output + data.delta }));
      break;
    }
    case "turn_changed": {
      const id = data.lease_id;
      const prev = next.history.find((item) => item.id === data.id);
      const merged = mergeturn(prev, data);
      next.history = putturn(next.history, merged);
      next.turns = { ...next.turns, [id]: merged };
      next.output = { ...next.output, [id]: merged.output };
      next.tools = { ...next.tools, [id]: merged.tools };
      edit(data.agent_id, (agent) => {
        if (agent.active_lease !== id) return agent;
        next.usage = { ...next.usage, [agent.id]: merged.usage };
        return { ...agent, turn_state: merged.state };
      });
      break;
    }
    case "tool_activity": {
      const id = data.lease_id;
      const item = { tool: data.tool, detail: data.detail };
      const list = [...(next.tools[id] ?? []).slice(-63), item];
      next.tools = { ...next.tools, [id]: list };
      patchturn(next, id, (turn) => ({ ...turn, tools: [...turn.tools.slice(-63), item] }));
      break;
    }
    case "post_created": {
      next.posts = put(next.posts, data).sort((a, b) => a.seq - b.seq);
      const updated = advancepost(next.postwindows[data.group_id], data.seq);
      if (updated) next.postwindows = { ...next.postwindows, [data.group_id]: updated };
      break;
    }
    case "cursor_updated":
      next.cursors = putcursor(next.cursors, data);
      break;
    case "task_changed":
      next.tasks = put(next.tasks, data);
      break;
    case "material_created":
      next.materials = put(next.materials, data);
      break;
    case "usage_updated":
      next.usage = { ...next.usage, [data.agent_id]: data.usage };
      patchturn(next, data.lease_id, (turn) => ({ ...turn, usage: data.usage }));
      break;
    case "workspace_changed":
      next.workspaces = { ...next.workspaces, [data.workspace_id]: event.seq };
      break;
    case "daemon_changed":
      if (freshdaemon(next.daemon, data)) next.daemon = data;
      break;
    case "project_changed":
      next.projects = put(next.projects, data);
      break;
    case "item_changed":
      next.items = put(next.items, data);
      break;
    case "item_deleted":
      next.items = next.items.filter((item) => item.id !== data.item_id);
      break;
    case "checkout_changed":
      next.checkouts = put(next.checkouts, data);
      break;
    case "interaction_changed":
      next.interactions = put(next.interactions, data);
      break;
  }
  return next;
}

export { apply as applyEvent };
