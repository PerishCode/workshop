import type { Group, Snapshot } from "@workshop/client";
import { isleader } from "../lib/format";
import { querygroups } from "../lib/query";

export function options(...values: string[]) {
  return values.map((value) => ({
    value,
    label: value === "pi" ? "Lathe" : value[0].toUpperCase() + value.slice(1).replace("_", " "),
  }));
}

export function filter(data: Snapshot, query = "") {
  return querygroups(data, query);
}

export function view(data: Snapshot, group: Group) {
  const matches = (row: { "group_id": string }) => row.group_id === group.id;
  const agents = data.agents.filter(matches).sort((a, b) => Number(isleader(b)) - Number(isleader(a)));
  const ids = new Set(agents.map((row) => row.id));
  return {
    group,
    project: data.projects.find((row) => row.group_id === group.id),
    items: data.items.filter(matches),
    checkouts: data.checkouts.filter(matches),
    agents,
    leases: data.leases.filter(matches),
    materials: data.materials.filter(matches),
    posts: data.posts.filter(matches).sort((a, b) => a.seq - b.seq),
    cursors: data.cursors.filter((row) => ids.has(row.agent_id)),
    tasks: data.tasks.filter(matches),
    turns: data.history.filter(matches).sort((a, b) => a.started_at.localeCompare(b.started_at)),
    postwindow: data.postwindows[group.id],
  };
}
