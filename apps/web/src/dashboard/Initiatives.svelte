<script lang="ts">
import type { Commandgroup, Dashboard, Snapshot } from "@workshop/client";
import { Button, Card, Line, Stack, Tag, Text } from "@workshop/components";
import type { Store } from "../lib/store";
import Secretarydesk from "../views/group/sub/Secretarydesk.svelte";

let {
  store,
  data,
  dashboard,
  opengroup,
  opentab,
}: {
  store?: Store;
  data: Snapshot;
  dashboard: Dashboard;
  opengroup?: (id: string) => void;
  opentab?: (next: "operations") => void;
} = $props();
let command = $derived(dashboard.command?.initiatives);
let pending = $derived(
  command?.pending_interactions ?? data.interactions.filter((row) => row.status === "pending").length,
);
let fallback = $derived<Commandgroup[]>(
  data.groups
    .filter((group) => group.status === "active")
    .map((group) => {
      const tasks = data.tasks.filter((task) => task.group_id === group.id);
      const agents = data.agents.filter((agent) => agent.group_id === group.id && !agent.retired_at);
      return {
        id: group.id,
        title: group.title,
        active_open_tasks: tasks.filter((task) => task.status === "open" || task.status === "repairing").length,
        working_agents: agents.filter((agent) => Boolean(agent.active_lease)).length,
        blocked_tasks: tasks.filter((task) => task.phase === "blocked").length,
        awaiting_review_tasks: tasks.filter((task) => task.status === "submitted").length,
      };
    }),
);
let groups = $derived(command?.active_groups ?? fallback);
function groupid(row: Commandgroup) {
  return row.group_id ?? row.id ?? "";
}
</script>

{#snippet pendingaction()}
  <Button size="sm" kind="ghost" label="Operations ↗" onclick={() => opentab?.("operations")} />
{/snippet}

{#snippet badges(row: Commandgroup)}
  {#if (row.active_open_tasks ?? 0) > 0}
    <Tag tone="accent">{row.active_open_tasks} active open</Tag>
  {/if}
  <Tag tone="ok">{row.working_agents ?? 0} working</Tag>
  {#if (row.blocked_tasks ?? 0) > 0}
    <Tag tone="danger">{row.blocked_tasks} blocked</Tag>
  {/if}
  {#if (row.firing_alerts ?? 0) > 0}
    <Tag tone="danger">{row.firing_alerts} firing alerts</Tag>
  {/if}
  {#if (row.awaiting_review_tasks ?? 0) > 0}
    <Tag>{row.awaiting_review_tasks} awaiting review</Tag>
  {/if}
{/snippet}

<Stack gap="0.6rem">
  <Line flow="fold" justify="space-between" gap="0.5rem"
    ><Text kind="heading">Pending Decisions &amp; Core Initiatives</Text></Line
  >
  {#if pending > 0}
    <Card compact mark="accent"
      ><Line flow="fold" justify="space-between" gap="0.5rem"
        ><Text>{pending} pending decisions need attention</Text>{@render pendingaction()}</Line
      ></Card
    >
  {/if}
  <Text kind="label">Active Workstreams</Text>
  {#each groups as row (groupid(row))}
    <Card compact onclick={() => opengroup?.(groupid(row))} label={row.title}>
      <Line flow="fold" justify="space-between" gap="0.5rem"
        ><Text kind="heading" as="span">{row.title}</Text><Text kind="muted">{row.updated_at ?? "Active"}</Text></Line
      >
      {#if row.latest_dispatch_summary ?? row.latest_dispatch?.summary}
        <Text kind="muted">{row.latest_dispatch_summary ?? row.latest_dispatch?.summary}</Text>
      {/if}
      <Line flow="fold" gap="0.35rem">{@render badges(row)}</Line>
    </Card>
  {:else}
    <Text kind="muted">No active workstreams.</Text>
  {/each}
  <Secretarydesk {store} snap={data} navigate={opengroup} />
</Stack>
