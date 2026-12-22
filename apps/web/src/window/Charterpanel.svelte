<script lang="ts">
import { Button, Card, Empty, Field, Line, Prose, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Snapshot } from "@workshop/client";
import type { Store } from "../lib/store";
import { chartermax, activegroups, bylawsset, democharter, groupsync, revlabel, savecharter } from "./charter";

let {
  store,
  data,
  opengroup,
}: {
  store: Store;
  data: Snapshot;
  opengroup?: (id: string) => void;
} = $props();

let charter = $derived(data.charter ?? democharter());
let groups = $derived(activegroups(data));
let editing = $state(false);
let draft = $state("");
let saving = $state(false);
let length = $derived(draft.trim().length);
let invalid = $derived(length === 0 || length > chartermax);
let warning = $derived(
  length === 0
    ? "Charter cannot be empty"
    : length > chartermax
      ? `Charter exceeds ${chartermax} characters`
      : undefined,
);

function edit() {
  draft = charter.body;
  editing = true;
}

async function save() {
  saving = true;
  const ok = await savecharter(store, draft);
  saving = false;
  if (ok) editing = false;
}
</script>

{#snippet charterhead()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.4rem">
      <Text kind="heading" as="span">Workshop Charter</Text>
      <Tag tone="accent">rev {charter.rev}</Tag>
      <Tag>{charter.body.length} / {chartermax}</Tag>
      <Text kind="muted">Updated {charter.updated_at}</Text>
    </Line>
    {#if editing}
      <Line flow="fold" gap="0.35rem">
        <Button size="sm" kind="ghost" label="Cancel" disabled={saving} onclick={() => (editing = false)} />
        <Button size="sm" kind="primary" label="Save" busy={saving} disabled={invalid} onclick={save} />
      </Line>
    {:else}
      <Button size="sm" icon="sliders" label="Edit" onclick={edit} />
    {/if}
  </Line>
{/snippet}

{#snippet charterbody()}
  {#if editing}
    <Field label="Charter" multiline rows={6} bind:value={draft} error={warning} />
    <Text kind="muted">{length} / {chartermax}</Text>
  {:else}
    <Prose text={charter.body} />
  {/if}
{/snippet}

{#snippet titlerow(group: Snapshot["groups"][number])}
  <Line flow="fold" gap="0.35rem">
    <Text kind="heading" as="span">{group.title}</Text>
    <Tag tone={bylawsset(group) ? "accent" : "neutral"}>{revlabel(group)}</Tag>
  </Line>
{/snippet}

{#snippet tags(sync: { insync: number; stale: number; detached: number })}
  <Tag tone="ok">{sync.insync} in-sync</Tag>
  {#if sync.stale > 0}
    <Tag tone="warn">{sync.stale} stale</Tag>
  {/if}
  {#if sync.detached > 0}
    <Tag>{sync.detached} detached</Tag>
  {/if}
{/snippet}

{#snippet bylawsrow(group: Snapshot["groups"][number])}
  {@const sync = groupsync(data, group)}
  <Card compact>
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Stack gap="0.2rem">
        {@render titlerow(group)}
        <Text kind={group.scope ? "body" : "muted"}>{group.scope || "No scope configured"}</Text>
      </Stack>
      <Line flow="fold" gap="0.3rem">
        {@render tags(sync)}
        <Button size="sm" kind="ghost" label="Open" disabled={!opengroup} onclick={() => opengroup?.(group.id)} />
      </Line>
    </Line>
  </Card>
{/snippet}

<Card>
  <Stack gap="0.6rem">
    {@render charterhead()}
    {@render charterbody()}
    <Rule label="Group Bylaws & Session Sync" />
    {#each groups as group (group.id)}
      {@render bylawsrow(group)}
    {:else}
      <Empty icon="sliders" title="No active groups" hint="Create a group to configure its scope and bylaws." />
    {/each}
  </Stack>
</Card>
