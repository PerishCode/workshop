<script lang="ts">
import { Button, Card, Line, Rule, Stack, Tag, Text, type Sign } from "@workshop/components";
import type { Dispatch, Secretaryradar, Snapshot } from "@workshop/client";
import { isleader } from "../../../lib/format";
import type { Store } from "../../../lib/store";

let {
  store,
  snap,
  initial,
  navigate,
}: { store?: Store; snap: Snapshot; initial?: Secretaryradar; navigate?: (id: string) => void } = $props();
let fetched = $state<Secretaryradar | null>(null);
let radar = $derived(
  fetched ?? initial ?? { secretary_group_id: null, groups: [], decisions: [], dispatches: [], alarms: [] },
);
let loading = $state(false);
let names = $derived(new Map(snap.groups.map((group) => [group.id, group.title])));
let agents = $derived(new Map(snap.agents.map((agent) => [agent.id, agent])));

function waketarget(alarm: Secretaryradar["alarms"][number]) {
  const id = (alarm as { "agent_id"?: string | null }).agent_id;
  if (!id) return null;
  const agent = agents.get(id);
  const name = agent?.name ?? id;
  const icon: Sign = agent && isleader(agent) ? "leader" : "worker";
  return { name, icon };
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

async function dispatch(dispatch: Dispatch, action: "deliver" | "cancel") {
  if (!store) return;
  await store.patchdispatch(dispatch.id, { action });
  fetched = {
    ...radar,
    dispatches: radar.dispatches.map((row) =>
      row.id === dispatch.id ? { ...row, status: action === "cancel" ? "cancelled" : "delivered" } : row,
    ),
  };
}

async function cancelwake(groupid: string, wakeid: string) {
  if (!store) return;
  await store.cancelwake(groupid, wakeid);
  fetched = { ...radar, alarms: radar.alarms.filter((row) => row.id !== wakeid) };
}

$effect(() => {
  if (!store || initial !== undefined) return;
  void refresh();
});
</script>

{#snippet refreshaction()}
  <Button size="sm" kind="ghost" label={loading ? "Refreshing" : "Refresh"} disabled={loading} onclick={refresh} />
{/snippet}

{#snippet alarmhead(alarm: Secretaryradar["alarms"][number])}
  {@const target = waketarget(alarm)}
  <Line flow="fold" gap="0.35rem">
    <Text kind="mono">{alarm.wake_at}</Text>
    {#if target}
      <Tag tone="accent" icon={target.icon} title={"Wake target: " + target.name}>@{target.name}</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet alarmrow(alarm: Secretaryradar["alarms"][number])}
  <Card compact>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      {@render alarmhead(alarm)}
      <Button size="sm" kind="ghost" label="Cancel" onclick={() => void cancelwake(alarm.group_id, alarm.id)} />
    </Line>
    <Text>{alarm.note}</Text>
  </Card>
{/snippet}

<Stack gap="0.75rem">
  <Rule label="Secretary Desk" action={refreshaction} />
  <Rule label="Key Decisions Radar" />
  {#each radar.decisions as decision (`${decision.kind}:${decision.group_id}:${decision.ref_id}`)}
    <Card compact onclick={() => navigate?.(decision.group_id)} label={decision.summary}>
      <Line flow="fold" justify="space-between" gap="0.4rem">
        <Tag tone="warn">{decision.kind}</Tag>
        <Text kind="muted">{decision.group_title}</Text>
      </Line>
      <Text>{decision.summary}</Text>
    </Card>
  {:else}
    <Text kind="muted">No pending decisions.</Text>
  {/each}
  <Rule label="Queued Dispatches" />
  {#each radar.dispatches.filter((row) => row.status === "queued") as item (item.id)}
    <Card compact>
      <Line flow="fold" justify="space-between" gap="0.4rem">
        <Tag>{item.trigger}</Tag>
        <Text kind="muted">{names.get(item.target_group_id) ?? item.target_group_id}</Text>
      </Line>
      <Text>{item.summary}</Text>
      <Line flow="fold" gap="0.3rem">
        <Button size="sm" kind="ghost" label="Deliver" onclick={() => void dispatch(item, "deliver")} />
        <Button size="sm" kind="ghost" label="Cancel" onclick={() => void dispatch(item, "cancel")} />
      </Line>
    </Card>
  {:else}
    <Text kind="muted">No queued dispatches.</Text>
  {/each}
  <Rule label="Self-Scheduled Wake Alarms" />
  {#each radar.alarms.filter((row) => row.status === "pending") as alarm (alarm.id)}
    {@render alarmrow(alarm)}
  {:else}
    <Text kind="muted">No pending wake alarms.</Text>
  {/each}
</Stack>
