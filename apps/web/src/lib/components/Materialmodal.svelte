<script lang="ts">
import { Button, Card, Console, Empty, Line, Modal, Note, Prose, Stack, Tag, Text } from "@workshop/components";
import type { Material } from "@workshop/client";
import { rolelabel } from "../format";
import type { Store, view } from "../store";

let {
  store,
  detail,
  id = $bindable(""),
  interactionid = $bindable(""),
}: {
  store?: Store;
  detail?: ReturnType<typeof view>;
  id?: string;
  interactionid?: string;
} = $props();

let remote = $state<Material | undefined>(undefined);
let loading = $state(false);
let failure = $state("");

let local = $derived(
  detail?.materials.find((row) => row.id === id) ??
    (!store?.api ? store?.data.materials.find((row) => row.id === id) : undefined),
);
let current = $derived(local ?? (remote?.id === id ? remote : undefined));
let versions = $derived(
  current && detail
    ? detail.materials.filter((row) => row.name === current.name).sort((a, b) => b.version - a.version)
    : [],
);
let agents = $derived(detail?.agents ?? store?.data.agents ?? []);
let author = $derived(
  current?.author_agent_id ? agents.find((agent) => agent.id === current.author_agent_id) : undefined,
);

$effect(() => {
  const matid = id;
  const intid = interactionid;
  const api = store?.api;
  if (!matid || local || !intid || !api) {
    remote = undefined;
    loading = false;
    failure = "";
    return;
  }
  let live = true;
  loading = true;
  failure = "";
  remote = undefined;
  api
    .getMaterial(matid, intid)
    .then((doc) => {
      if (live) remote = doc;
    })
    .catch((error) => {
      if (live) failure = error instanceof Error ? error.message : String(error);
    })
    .finally(() => {
      if (live) loading = false;
    });
  return () => {
    live = false;
  };
});

function close() {
  id = "";
  interactionid = "";
}

function setopen(next: boolean) {
  if (!next) close();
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
    <Button size="sm" label="Close" onclick={close} />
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
  {:else if loading}
    <Text kind="muted">Loading material…</Text>
  {:else if failure}
    <Note tone="danger">{failure}</Note>
  {:else}
    <Empty icon="file" title="Material not found" hint="This material is not available in the current group." />
  {/if}
</Modal>
