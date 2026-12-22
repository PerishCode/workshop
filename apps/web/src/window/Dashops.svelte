<script lang="ts">
import type { Dispatch, Groupinspection, Snapshot } from "@workshop/client";
import { Button, Card, Line, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Store } from "../lib/store";
import Inspectionspanel from "./Inspectionspanel.svelte";
import Livetasks from "./Livetasks.svelte";

let {
  store,
  data,
  scope = "",
  openagent,
  opengroup,
  initialdispatches,
  initialinspections,
  inspectionsunavailable,
}: {
  store?: Store;
  data: Snapshot;
  scope?: string;
  openagent?: (groupid: string, agentid: string) => void;
  opengroup?: (id: string) => void;
  initialdispatches?: Dispatch[];
  initialinspections?: Groupinspection[];
  inspectionsunavailable?: boolean;
} = $props();

let fetched = $state.raw<Dispatch[] | null>(null);
let loading = $state(false);
let items = $derived(fetched ?? initialdispatches ?? []);
let visible = $derived(items.filter((row) => row.status === "queued" && (!scope || row.target_group_id === scope)));
let names = $derived(new Map(data.groups.map((row) => [row.id, row.title])));

async function refresh() {
  if (!store?.api) return;
  loading = true;
  try {
    fetched = await store.api.listDispatches({
      status: "queued",
      target_group_id: scope || undefined,
      limit: 10,
    });
  } catch {
    fetched = [];
  } finally {
    loading = false;
  }
}

$effect(() => {
  void scope;
  if (initialdispatches !== undefined || !store?.api) return;
  void refresh();
});
</script>

{#snippet dispatchrefresh()}
  <Button
    size="sm"
    kind="ghost"
    icon="refresh"
    label="Refresh"
    busy={loading}
    disabled={!store?.api}
    onclick={refresh}
  />
{/snippet}

{#snippet dispatchrow(row: Dispatch)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.35rem">
      <Tag tone="accent">{row.trigger}</Tag>
      <Tag>{names.get(row.target_group_id) ?? row.target_group_id}</Tag>
      <Text kind="heading" as="span">{row.summary}</Text>
    </Line>
    {#if opengroup}
      <Button size="sm" kind="ghost" label="Open" onclick={() => opengroup(row.target_group_id)} />
    {/if}
  </Line>
{/snippet}

<Stack gap="0.9rem">
  <Livetasks {data} {scope} open={openagent} />
  <Card compact mark={visible.length ? "accent" : "neutral"}>
    <Rule label={"Secretary Queued Dispatches (" + visible.length + ")"} action={dispatchrefresh} />
    <Stack gap="0.45rem">
      {#each visible as row (row.id)}
        {@render dispatchrow(row)}
      {:else}
        <Text kind="muted">No queued secretary dispatches.</Text>
      {/each}
    </Stack>
  </Card>
  <Inspectionspanel
    {store}
    {data}
    {scope}
    initial={initialinspections}
    unavailable={inspectionsunavailable}
    {opengroup}
  />
</Stack>
