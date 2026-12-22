<script lang="ts">
import type { Group } from "@workshop/client";
import { Button, Card, Field, Form, Line, Rule, Stack, Tag, Text } from "@workshop/components";
import { groupretired, tagsign } from "../../../lib/format";
import type { Store } from "../../../lib/store";
import { labelerror, labelmax, labelpresets, labeltone, normalizelabel } from "../../../window/charter";

let { store, group }: { store: Store; group: Group } = $props();

let draft = $state("");
let saving = $state(false);
let locked = $derived(groupretired(group));
let current = $derived(group.labels ?? []);
let error = $derived(labelerror(draft, current));
let clean = $derived(normalizelabel(draft));

async function addlabel(value: string) {
  if (saving || locked) return;
  saving = true;
  const ok = await store.updateGroup(group.id, { add_labels: [value] }, `Added label ${value}`);
  saving = false;
  return ok;
}

async function removelabel(value: string) {
  if (saving || locked) return;
  saving = true;
  await store.updateGroup(group.id, { remove_labels: [value] }, `Removed label ${value}`);
  saving = false;
}

async function togglepreset(preset: string) {
  if (current.includes(preset)) await removelabel(preset);
  else await addlabel(preset);
}

async function submit() {
  if (!clean || error) return;
  if (await addlabel(clean)) draft = "";
}
</script>

{#snippet badge(item: string)}
  {@const icon = tagsign(item)}
  <Line gap="0.2rem">
    {#if icon}
      <Tag tone={labeltone(item)} {icon} title={item} />
    {:else}
      <Tag tone={labeltone(item)} title={item}>{item}</Tag>
    {/if}
    {#if !locked}
      <Button
        size="sm"
        kind="ghost"
        icon="close"
        aria={"Remove label " + item}
        disabled={saving}
        onclick={() => void removelabel(item)}
      />
    {/if}
  </Line>
{/snippet}

{#snippet presets()}
  <Rule label="Presets" />
  <Line flow="fold" gap="0.35rem">
    {#each labelpresets as preset (preset)}
      {@const active = current.includes(preset)}
      <Button
        size="sm"
        pill
        icon={tagsign(preset) ?? undefined}
        tone={active ? labeltone(preset) : "neutral"}
        kind={active ? "secondary" : "ghost"}
        label={(active ? "✓ " : "+ ") + preset}
        disabled={saving}
        onclick={() => void togglepreset(preset)}
      />
    {/each}
  </Line>
{/snippet}

{#snippet editor()}
  <Rule label="Custom Label" />
  <Form busy={saving} onsubmit={submit}>
    <Line flow="fold" gap="0.45rem">
      <Field label="Add custom label" placeholder="domain:infra" mono bind:value={draft} {error} />
      <Button size="sm" kind="primary" label="Add Label" submit busy={saving} disabled={!clean || Boolean(error)} />
    </Line>
  </Form>
{/snippet}

<Card>
  <Stack gap="0.6rem">
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading" as="span">Group Labels</Text>
      <Tag tone="accent">{current.length} / {labelmax}</Tag>
    </Line>
    <Line flow="fold" gap="0.35rem">
      {#each current as item (item)}
        {@render badge(item)}
      {:else}
        <Text kind="muted">No labels assigned to this group.</Text>
      {/each}
    </Line>
    {#if !locked}
      {@render presets()}
      {@render editor()}
    {/if}
  </Stack>
</Card>
