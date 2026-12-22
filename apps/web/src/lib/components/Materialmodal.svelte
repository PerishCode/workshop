<script lang="ts">
import { Button, Card, Console, Empty, Line, Modal, Prose, Stack, Tag, Text } from "@workshop/components";
import type { Material } from "@workshop/client";
import { rolelabel } from "../format";
import type { view } from "../store";

let {
  detail,
  id = $bindable(""),
}: {
  detail?: ReturnType<typeof view>;
  id?: string;
} = $props();

let current = $derived(detail?.materials.find((row) => row.id === id));
let versions = $derived(
  current && detail
    ? detail.materials.filter((row) => row.name === current.name).sort((a, b) => b.version - a.version)
    : [],
);
let author = $derived(
  current?.author_agent_id && detail ? detail.agents.find((agent) => agent.id === current.author_agent_id) : undefined,
);

function setopen(next: boolean) {
  if (!next) id = "";
}
</script>

{#snippet docbody(doc: Material)}
  {#if doc.kind === "diff" || doc.kind === "log"}
    <Console label={doc.name + " · v" + doc.version} output={doc.content} />
  {:else}
    <Card compact>
      <Prose text={doc.content} />
    </Card>
  {/if}
{/snippet}

{#snippet versionbar(doc: Material)}
  <Line flow="fold" gap="0.3rem">
    {#each versions as item (item.id)}
      <Button
        size="sm"
        kind={item.id === doc.id ? "primary" : "ghost"}
        label={"v" + item.version}
        onclick={() => (id = item.id)}
      />
    {/each}
  </Line>
{/snippet}

{#snippet meta(doc: Material)}
  <Stack gap="0.25rem">
    <Line flow="fold" gap="0.4rem">
      <Tag tone="accent">{doc.kind}</Tag>
      <Tag>v{doc.version}</Tag>
    </Line>
    <Text kind="muted">
      {author ? "Authored by " + author.name + " (" + rolelabel(author) + ")" : "Authored by Operator"}
    </Text>
  </Stack>
{/snippet}

{#snippet footer()}
  <Line justify="end">
    <Button size="sm" label="Close" onclick={() => (id = "")} />
  </Line>
{/snippet}

<Modal title={current ? current.name : "Material"} size="lg" bind:open={() => Boolean(id), setopen} {footer}>
  {#if current}
    <Stack gap="0.75rem">
      {@render meta(current)}
      {#if versions.length > 1}
        {@render versionbar(current)}
      {/if}
      {@render docbody(current)}
    </Stack>
  {:else}
    <Empty icon="file" title="Material not found" hint="This material is not available in the current group." />
  {/if}
</Modal>
