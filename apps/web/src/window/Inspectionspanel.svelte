<script lang="ts">
import { ApiError, type Group, type Groupinspection, type Snapshot } from "@workshop/client";
import { Button, Card, Empty, Line, Note, Rule, Stack, Tag, Text } from "@workshop/components";
import { clock, groupretired, tagsign } from "../lib/format";
import { labeltone } from "./charter";
import type { Store } from "../lib/store";

let {
  store,
  data,
  scope = "",
  initial,
  unavailable,
  opengroup,
}: {
  store?: Store;
  data: Snapshot;
  scope?: string;
  initial?: Groupinspection[];
  unavailable?: boolean;
  opengroup?: (id: string) => void;
} = $props();

let fetched = $state.raw<Groupinspection[] | null>(null);
let loading = $state(false);
let missing = $state(false);
let restricted = $state(false);
let triggering = $state("");

let items = $derived(fetched ?? initial ?? []);
let ismissing = $derived(unavailable ?? missing);
let groups = $derived(new Map(data.groups.map((row) => [row.id, row])));
let residents = $derived(
  data.groups.filter((row) => !groupretired(row) && row.labels?.includes("resident") && (!scope || row.id === scope)),
);
let visible = $derived(scope ? items.filter((row) => row.group_id === scope) : items);

function statustone(status: string): "neutral" | "accent" | "ok" | "warn" | "danger" {
  if (status === "completed") return "ok";
  if (status === "running") return "accent";
  if (status === "failed") return "danger";
  return "neutral";
}

function groupname(id: string) {
  return groups.get(id)?.title ?? id;
}

async function refresh() {
  if (!store?.api) return;
  loading = true;
  missing = false;
  restricted = false;
  try {
    const res = await store.api.listInspections({ group_id: scope || undefined, limit: 20 });
    fetched = res.inspections;
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) missing = true;
    else if (error instanceof ApiError && error.status === 403) restricted = true;
    fetched = [];
  } finally {
    loading = false;
  }
}

async function inspect(group: Group) {
  triggering = group.id;
  try {
    if (store?.api) {
      const res = await store.api.triggerInspect({ group_id: group.id, force: false });
      fetched = [res.inspection, ...items.filter((row) => row.id !== res.inspection.id)];
      store.notify(`Inspection started for ${group.title}`);
    } else {
      const demo: Groupinspection = {
        id: store?.id() ?? `insp-${group.id}`,
        group_id: group.id,
        trigger: "manual",
        status: "running",
        summary: "Manual blindspot inspection queued",
        started_at: new Date().toISOString(),
        ended_at: null,
      };
      fetched = [demo, ...items];
      store?.notify(`Inspection started for ${group.title}`);
    }
  } catch (error) {
    store?.notify(error instanceof Error ? error.message : String(error), true);
  } finally {
    triggering = "";
  }
}

$effect(() => {
  void scope;
  if (initial !== undefined || unavailable !== undefined) return;
  if (!store?.api) return;
  void refresh();
});
</script>

{#snippet refreshbtn()}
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

{#snippet residentrow(group: Group)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.35rem">
      <Text kind="heading" as="span">{group.title}</Text>
      <Tag tone={labeltone("resident")} icon={tagsign("resident") ?? undefined} title="resident" />
      {#if group.labels?.includes("inspect:auto")}
        <Tag tone={labeltone("inspect:auto")} icon={tagsign("inspect:auto") ?? undefined} title="inspect:auto" />
      {/if}
    </Line>
    <Line flow="fold" gap="0.3rem">
      {#if opengroup}
        <Button size="sm" kind="ghost" label="Open" onclick={() => opengroup(group.id)} />
      {/if}
      <Button
        size="sm"
        kind="secondary"
        label="Inspect"
        busy={triggering === group.id}
        disabled={Boolean(triggering) || ismissing || restricted}
        onclick={() => void inspect(group)}
      />
    </Line>
  </Line>
{/snippet}

{#snippet statusbadge(row: Groupinspection)}
  <Tag tone={statustone(row.status)} dot={row.status === "running"} pulse={row.status === "running"}>
    {row.status}
  </Tag>
{/snippet}

{#snippet openaction(id: string)}
  {#if opengroup}
    <Button size="sm" kind="ghost" label="Open" onclick={() => opengroup(id)} />
  {/if}
{/snippet}

{#snippet inspectionrow(row: Groupinspection)}
  <Card compact mark={statustone(row.status)}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line flow="fold" gap="0.35rem">
        {@render statusbadge(row)}
        <Tag>{row.trigger}</Tag>
        <Text kind="heading" as="span">{groupname(row.group_id)}</Text>
      </Line>
      <Line flow="fold" gap="0.35rem">
        <Text kind="mono">{clock(row.started_at)}</Text>
        {@render openaction(row.group_id)}
      </Line>
    </Line>
    <Text kind={row.summary ? "body" : "muted"}>{row.summary || "Inspection running without summary yet."}</Text>
  </Card>
{/snippet}

{#snippet residentlist()}
  <Rule label={"Resident Groups (" + residents.length + ")"} />
  <Stack gap="0.4rem">
    {#each residents as group (group.id)}
      {@render residentrow(group)}
    {/each}
  </Stack>
{/snippet}

<Card>
  <Stack gap="0.6rem">
    <Rule label="Resident Blindspot Inspections" action={refreshbtn} />
    {#if ismissing}
      <Note tone="warn">Resident inspections unavailable on this daemon (HTTP 404). Upgrade workshopd to enable.</Note>
    {:else if restricted}
      <Note tone="neutral">Secretary authorization is required to list or trigger resident inspections.</Note>
    {/if}
    {#if residents.length}
      {@render residentlist()}
    {:else}
      <Text kind="muted">No active groups labeled resident. Label a group as resident in Group Governance.</Text>
    {/if}
    <Rule label="Recent Inspections" />
    {#each visible as row (row.id)}
      {@render inspectionrow(row)}
    {:else}
      <Empty
        icon="sliders"
        title="No blindspot inspections yet"
        hint="Periodic or manual inspections for resident groups will appear here."
      />
    {/each}
  </Stack>
</Card>
