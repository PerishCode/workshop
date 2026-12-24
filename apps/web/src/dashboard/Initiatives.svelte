<script lang="ts">
import type { Commandgroup, Dashboard, Dispatch, Secretaryradar, Snapshot } from "@workshop/client";
import { Button, Card, Line, Segment, Stack, Text } from "@workshop/components";
import type { Store } from "../lib/store";
import Idle from "./sub/Idle.svelte";
import Refresh from "./sub/Refresh.svelte";
import Decisions from "./sub/Decisions.svelte";
import Queue from "./sub/Queue.svelte";
import Domains from "./sub/Domains.svelte";
import Rows from "./sub/Rows.svelte";

type View = "active" | "domain" | "decisions" | "queue";
type Decision = { group_id: string; group_title?: string; summary: string; created_at: string; kind?: string };

let {
  store,
  data,
  dashboard,
  opengroup,
}: {
  store?: Store;
  data: Snapshot;
  dashboard: Dashboard;
  opengroup?: (id: string) => void;
  opentab?: (next: "operations") => void;
} = $props();
let view = $state<View>("active");
let all = $state(false);
let collapsed = $state(false);
let fetched = $state<Secretaryradar | null>(null);
let loading = $state(false);
let command = $derived(dashboard.command?.initiatives);
let fallback = $derived<Commandgroup[]>(
  data.groups.map((group) => {
    const tasks = data.tasks.filter((task) => task.group_id === group.id);
    const agents = data.agents.filter((agent) => agent.group_id === group.id && !agent.retired_at);
    return {
      id: group.id,
      title: group.title,
      status: group.status === "active" ? "working" : "idle",
      active_open_tasks: tasks.filter((task) => task.status === "open" || task.status === "repairing").length,
      working_agents: agents.filter((agent) => Boolean(agent.active_lease)).length,
      blocked_tasks: tasks.filter((task) => task.phase === "blocked").length,
      awaiting_review_tasks: tasks.filter((task) => task.status === "submitted").length,
      "last_activity_at": group.updated_at,
    };
  }),
);
let groups = $derived(
  command?.active_groups || command?.idle_groups
    ? [...(command.active_groups ?? []), ...(command.idle_groups ?? [])]
    : fallback,
);
let idle = $derived(groups.filter((row) => row.status === "idle"));
let active = $derived(groups.filter((row) => row.status !== "idle"));
let rows = $derived(all ? groups : active);
let decisions = $derived<Decision[]>(
  fetched?.decisions.map((row) => ({
    group_id: row.group_id,
    group_title: row.group_title,
    summary: row.summary,
    created_at: row.created_at,
    kind: row.kind,
  })) ??
    data.interactions
      .filter((row) => row.status === "pending")
      .map((row) => ({
        group_id: row.source_group_id,
        group_title: data.groups.find((group) => group.id === row.source_group_id)?.title,
        summary: row.title,
        created_at: row.created_at,
      })),
);
let dispatches = $derived(fetched?.dispatches.filter((row) => row.status === "queued") ?? []);
let alarms = $derived(fetched?.alarms.filter((row) => !["cancelled", "fired"].includes(String(row.status))) ?? []);
let decisioncount = $derived(command?.pending_interactions ?? decisions.length);
let timercount = $derived(
  (command?.active_timers ?? alarms.length) + (command?.queued_dispatches ?? dispatches.length),
);
let options = $derived([
  { label: "Active", value: "active" },
  { label: "By Domain", value: "domain" },
  { label: "Decisions", value: "decisions", count: decisioncount },
  { label: "Queued & Timers", value: "queue", count: timercount },
]);

function groupid(row: Commandgroup) {
  return row.group_id ?? row.id ?? "";
}
function domain(row: Commandgroup) {
  return row.domain_label ?? row.deputy_label ?? "General";
}
function domainrows() {
  const result = new Map<string, Commandgroup[]>();
  for (const row of rows) result.set(domain(row), [...(result.get(domain(row)) ?? []), row]);
  return [...result.entries()];
}
async function refresh() {
  if (!store) return;
  loading = true;
  try {
    fetched = await store.radar();
  } finally {
    loading = false;
  }
}
async function dispatch(item: Dispatch, action: "deliver" | "cancel") {
  if (!store) return;
  await store.patchdispatch(item.id, { action });
  if (fetched)
    fetched = {
      ...fetched,
      dispatches: fetched.dispatches.map((row) =>
        row.id === item.id ? { ...row, status: action === "cancel" ? "cancelled" : "delivered" } : row,
      ),
    };
}
function deliver(item: Dispatch, action: "deliver" | "cancel") {
  void dispatch(item, action);
}
async function cancelwake(groupid: string, wakeid: string) {
  if (!store) return;
  await store.cancelwake(groupid, wakeid);
  if (fetched) fetched = { ...fetched, alarms: fetched.alarms.filter((row) => row.id !== wakeid) };
}
function toggle() {
  collapsed = !collapsed;
  globalThis.localStorage?.setItem("workshop.dashboard.workstreams.collapsed", String(collapsed));
}
$effect(() => {
  collapsed = globalThis.localStorage?.getItem("workshop.dashboard.workstreams.collapsed") === "true";
});
$effect(() => {
  if (store && fetched === null) void refresh();
});
</script>

<Card compact>
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Text kind="heading">Workstreams · {active.length} active · {decisioncount} decision · {timercount} timers</Text>
    <Line flow="fold" gap="0.35rem">
      <Refresh visible={view === "decisions" || view === "queue"} {loading} onclick={refresh} />
      <Button size="sm" kind="ghost" label={collapsed ? "Expand" : "Collapse"} expanded={!collapsed} onclick={toggle} />
    </Line>
  </Line>
  {#if !collapsed}
    <Stack gap="0.45rem">
      <Line flow="fold" justify="space-between" gap="0.45rem">
        <Segment label="Workstreams views" mode="tabs" {options} bind:value={view} />
      </Line>
      <Idle count={idle.length} active={view === "active"} {all} onclick={() => (all = !all)} />
      {#if view === "decisions"}
        <Decisions items={decisions} onclick={opengroup} />
      {:else if view === "queue"}
        <Queue {dispatches} {alarms} {deliver} wake={cancelwake} />
      {:else if view === "domain"}
        <Domains items={domainrows()} />
      {:else}
        <Rows items={rows} onclick={opengroup} />
      {/if}
    </Stack>
  {/if}
</Card>
