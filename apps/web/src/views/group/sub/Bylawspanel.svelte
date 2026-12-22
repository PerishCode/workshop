<script lang="ts">
import { Button, Card, Console, Field, Line, Prose, Segment, Stack, Tag, Text } from "@workshop/components";
import type { Detail, Groupprompt, Snapshot } from "@workshop/client";
import { groupretired } from "../../../lib/format";
import type { Store } from "../../../lib/store";
import {
  bylawsmax,
  scopemax,
  bylawsset,
  democharter,
  demoprompt,
  groupsync,
  savebylaws,
  syncwords,
} from "../../../window/charter";

let {
  store,
  detail,
  snap,
}: {
  store: Store;
  detail: Detail;
  snap: Snapshot;
} = $props();

const views = [
  { label: "Leader View", value: "leader" },
  { label: "Worker View", value: "worker" },
];
let group = $derived(detail.group);
let locked = $derived(groupretired(group));
let sync = $derived(groupsync(snap, group));
let editing = $state(false);
let scope = $state("");
let bylaws = $state("");
let saving = $state(false);
let view = $state("leader");
let live = $state.raw<Groupprompt | null>(null);
let prompt = $derived(live ?? demoprompt(snap, group));
let signature = $derived(
  [group.id, group.bylaws_rev ?? 0, snap.charter?.rev ?? 0, ...sync.agents.map((row) => row.agent.active_lease)].join(
    "|",
  ),
);
let warning = $derived(
  scope.trim().length > scopemax
    ? `Scope exceeds ${scopemax} characters`
    : bylaws.trim().length > bylawsmax
      ? `Bylaws exceed ${bylawsmax} characters`
      : undefined,
);

$effect(() => {
  void signature;
  const target = group.id;
  if (!store.api) {
    live = null;
    return;
  }
  let current = true;
  store.api
    .getGroupPrompt(target)
    .then((next) => {
      if (current) live = next;
    })
    .catch(() => {
      if (current) live = null;
    });
  return () => {
    current = false;
  };
});

function edit() {
  scope = group.scope ?? "";
  bylaws = group.goal ?? "";
  editing = true;
}

async function save() {
  saving = true;
  const ok = await savebylaws(store, group, scope, bylaws);
  saving = false;
  if (ok) editing = false;
}
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.4rem">
      <Text kind="heading" as="span">Group Scope & Bylaws</Text>
      <Tag tone={bylawsset(group) ? "accent" : "neutral"}>rev {group.bylaws_rev ?? 0}</Tag>
      <Tag>Charter rev {(snap.charter ?? democharter()).rev}</Tag>
    </Line>
    {#if editing}
      <Line flow="fold" gap="0.35rem">
        <Button size="sm" kind="ghost" label="Cancel" disabled={saving} onclick={() => (editing = false)} />
        <Button size="sm" kind="primary" label="Save" busy={saving} disabled={Boolean(warning)} onclick={save} />
      </Line>
    {:else if !locked}
      <Button size="sm" icon="sliders" label="Edit" onclick={edit} />
    {/if}
  </Line>
{/snippet}

{#snippet reading()}
  {#if editing}
    <Field label="Scope" bind:value={scope} error={scope.trim().length > scopemax ? warning : undefined} />
    <Field label="Bylaws" multiline rows={5} bind:value={bylaws} error={warning} />
    <Text kind="muted">{scope.trim().length} / {scopemax} · {bylaws.trim().length} / {bylawsmax}</Text>
  {:else}
    <Text kind="label">Scope</Text>
    <Text kind={group.scope ? "body" : "muted"}>{group.scope || "No scope configured"}</Text>
    <Text kind="label">Bylaws</Text>
    {#if group.goal}
      <Prose text={group.goal} />
    {:else}
      <Text kind="muted">No bylaws recorded.</Text>
    {/if}
  {/if}
{/snippet}

{#snippet chips()}
  <Line flow="fold" gap="0.3rem">
    {#each sync.agents as row (row.agent.id)}
      <Tag tone={row.state === "in_sync" ? "ok" : row.state === "stale" ? "warn" : "neutral"}>
        {row.agent.name} · {row.leader ? "Leader" : "Worker"} · {syncwords(row, snap, group)}
      </Tag>
    {:else}
      <Text kind="muted">No active agents in this group.</Text>
    {/each}
  </Line>
{/snippet}

<Card>
  <Stack gap="0.55rem">
    {@render head()}
    {@render reading()}
    <Text kind="label">Session Sync Status</Text>
    {@render chips()}
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Text kind="label">Composed System Prompt</Text>
      <Segment label="Prompt view" options={views} bind:value={view} />
    </Line>
    <Console
      compact
      label={view === "leader" ? "Leader System Prompt" : "Worker System Prompt"}
      output={view === "leader" ? prompt.prompts.leader : prompt.prompts.worker}
    />
  </Stack>
</Card>
