import type { Charter, Group, Grouppatch, Groupprompt, Lease, Snapshot } from "@workshop/client";
import { at } from "../lib/fixture";
import { groupretired, isleader, isretired } from "../lib/format";
import type { Store } from "../lib/store";

export const chartermax = 2000;
export const bylawsmax = 1500;
export const scopemax = 160;
export const labelmax = 16;
export const labelpattern = /^[a-z0-9][a-z0-9:_-]{0,31}$/;
export const labelpresets = ["resident", "ephemeral", "core-business", "routing:light-canary", "inspect:auto"] as const;

export function normalizelabel(raw: string): string {
  return raw.trim().toLowerCase();
}

export function labelerror(raw: string, existing: string[] = []): string | undefined {
  const clean = normalizelabel(raw);
  if (!clean) return undefined;
  if (!labelpattern.test(clean)) return "Use 1-32 lowercase letters, digits, :, _, or - starting with a-z or 0-9";
  if (existing.includes(clean)) return "Label already added";
  if (existing.length >= labelmax) return `Maximum ${labelmax} labels per group`;
  return undefined;
}

export function labeltone(label: string): "neutral" | "accent" | "ok" | "warn" | "danger" {
  if (label === "resident") return "ok";
  if (label === "core-business" || label === "inspect:auto" || label.startsWith("inspect:")) return "accent";
  if (label === "routing:light-canary" || label.startsWith("routing:")) return "warn";
  return "neutral";
}

export function applylabels(existing: string[] | undefined, body: Grouppatch): string[] {
  const base = body.labels !== undefined ? body.labels.map(normalizelabel) : (existing ?? []).map(normalizelabel);
  const set = new Set(base.filter((item) => labelpattern.test(item)));
  for (const raw of body.add_labels ?? []) {
    const clean = normalizelabel(raw);
    if (!labelpattern.test(clean)) throw new Error(`Invalid group label: ${raw}`);
    set.add(clean);
  }
  for (const raw of body.remove_labels ?? []) {
    const clean = normalizelabel(raw);
    if (clean) set.delete(clean);
  }
  if (set.size > labelmax) throw new Error(`Too many group labels (max ${labelmax})`);
  return [...set].sort();
}

export function patchgroup(group: Group | undefined, id: string, body: Grouppatch): Group {
  if (!group) throw new Error(`Group not found: ${id}`);
  const haslabels =
    body.labels !== undefined || Boolean(body.add_labels?.length) || Boolean(body.remove_labels?.length);
  return {
    ...group,
    title: body.title ?? group.title,
    scope: body.scope !== undefined ? body.scope || null : group.scope,
    goal: body.bylaws !== undefined ? body.bylaws || null : body.goal !== undefined ? body.goal || null : group.goal,
    status: body.status ?? group.status,
    labels: haslabels ? applylabels(group.labels, body) : group.labels,
    updated_at: at,
  };
}

export function democharter(): Charter {
  return {
    body: "Work as one fleet: keep every change small, verified and reported on the board. Ask the human only when blocked.",
    rev: 1,
    updated_at: at,
  };
}

function syncstate(lease: Lease | undefined, charter: number, bylaws: number) {
  if (!lease) return "detached";
  const match = (lease.charter_rev ?? charter) === charter && (lease.bylaws_rev ?? bylaws) === bylaws;
  return match ? "in_sync" : "stale";
}

export function syncwords(
  row: { state: string; charter: number | null; bylaws: number | null },
  snap: Snapshot,
  group: Group,
) {
  if (row.state === "in_sync") return "in-sync";
  if (row.state === "detached") return "detached";
  return `stale charter r${row.charter}/${snap.charter?.rev ?? 1} · bylaws r${row.bylaws}/${group.bylaws_rev ?? 0}`;
}

export function groupsync(data: Snapshot, group: Group) {
  const charter = data.charter?.rev ?? 1;
  const bylaws = group.bylaws_rev ?? 0;
  const agents = data.agents
    .filter((row) => row.group_id === group.id && !isretired(row))
    .map((agent) => {
      const lease = data.leases.find((row) => row.id === agent.active_lease && row.active);
      const state = syncstate(lease, charter, bylaws);
      return {
        agent,
        state,
        leader: isleader(agent),
        charter: lease?.charter_rev ?? (lease ? charter : null),
        bylaws: lease?.bylaws_rev ?? (lease ? bylaws : null),
      };
    });
  const count = (state: string) => agents.filter((row) => row.state === state).length;
  return { insync: count("in_sync"), stale: count("stale"), detached: count("detached"), agents };
}

export function demoprompt(data: Snapshot, group: Group): Groupprompt {
  const charter = data.charter ?? democharter();
  const rev = group.bylaws_rev ?? 0;
  const lines = [group.scope ? "Scope: " + group.scope : "", group.goal ?? ""].filter(Boolean).join("\n");
  const shared =
    `[Workshop Charter · rev ${charter.rev}]\n${charter.body}\n\n` +
    `[Group Bylaws · ${group.title} · rev ${rev}]\n${lines || "No group scope or bylaws recorded."}`;
  const sync = groupsync(data, group);
  return {
    group_id: group.id,
    group_title: group.title,
    scope: group.scope ?? null,
    bylaws: group.goal,
    bylaws_rev: rev,
    charter,
    prompts: { leader: "Role: Leader\n\n" + shared, worker: "Role: Worker\n\n" + shared },
    agents: sync.agents.map((row) => ({
      agent_id: row.agent.id,
      name: row.agent.name,
      role: row.leader ? "leader" : "worker",
      lease_id: row.agent.active_lease,
      charter_rev: row.charter,
      bylaws_rev: row.bylaws,
      in_sync: row.state === "in_sync",
      status: row.state as "in_sync" | "stale" | "detached",
    })),
    sync: { in_sync: sync.insync, stale: sync.stale, detached: sync.detached },
  };
}

export function bylawsset(group: Group) {
  return Boolean(group.bylaws_rev) || Boolean(group.scope) || Boolean(group.goal);
}

export function revlabel(group: Group) {
  return bylawsset(group) ? `bylaws rev ${group.bylaws_rev ?? 0}` : "Unconfigured";
}

export function activegroups(data: Snapshot) {
  return data.groups.filter((row) => !groupretired(row));
}

export function savecharter(store: Store, body: string) {
  const text = body.trim();
  if (!text || text.length > chartermax) {
    store.notify(`Charter must be 1-${chartermax} characters`, true);
    return Promise.resolve(false);
  }
  const current = store.data.charter ?? democharter();
  return store.run(
    "Charter saved",
    async (api) => (await api.patchCharter(text)).charter,
    (): Charter => ({
      body: text,
      rev: text === current.body ? current.rev : current.rev + 1,
      updated_at: at,
    }),
    (data) => store.change({ type: "charter_changed", data }),
  );
}

export function savebylaws(store: Store, group: Group, scope: string, bylaws: string) {
  const area = scope.trim();
  const text = bylaws.trim();
  if (area.length > scopemax || text.length > bylawsmax) {
    store.notify(`Scope max ${scopemax}, bylaws max ${bylawsmax} characters`, true);
    return Promise.resolve(false);
  }
  return store.run(
    "Bylaws saved",
    async (api) => (await api.patchGroup(group.id, { scope: area, bylaws: text })).group,
    (): Group => {
      const changed = area !== (group.scope ?? "") || text !== (group.goal ?? "");
      return {
        ...group,
        scope: area || null,
        goal: text || null,
        bylaws_rev: (group.bylaws_rev ?? 0) + (changed ? 1 : 0),
        updated_at: at,
      };
    },
    (data) => store.change({ type: "group_changed", data }),
  );
}
