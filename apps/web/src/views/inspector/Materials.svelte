<script lang="ts">
import {
  Empty,
  Row,
  Card,
  Console,
  Form,
  Field,
  Line,
  Stack,
  Button,
  Tag,
  Text,
  Pick,
  Grid,
  Prose,
} from "@workshop/components";
import type { Kind, Material } from "@workshop/client";
import { options, type Drill, type Panel } from "../../lib/store";
import { groupretired, rolelabel } from "../../lib/format";
import { at } from "../../lib/fixture";

let {
  store,
  detail,
  focus = "",
  inspect,
}: Panel & {
  focus?: string;
  inspect?: (target: Drill) => void;
} = $props();

let locked = $derived(groupretired(detail.group));

let filter = $state("all");
let editing = $state(false);
let activeid = $state("");
let name = $state("");
let kind = $state<Kind>("note");
let content = $state("");

let catalog = $derived(
  [...detail.materials]
    .filter((row) => filter === "all" || row.kind === filter)
    .sort((a, b) => a.name.localeCompare(b.name) || b.version - a.version),
);
let groups = $derived.by(() => {
  const map = new Map<string, Material[]>();
  for (const row of catalog) {
    const list = map.get(row.name) ?? [];
    list.push(row);
    map.set(row.name, list);
  }
  return [...map.entries()].map(([title, items]) => ({ title, items, latest: items[0] }));
});
let current = $derived(
  detail.materials.find((row) => row.id === (activeid || focus)) ??
    (focus ? detail.materials.find((row) => row.id === focus) : undefined),
);
let versions = $derived(
  current ? detail.materials.filter((row) => row.name === current.name).sort((a, b) => b.version - a.version) : [],
);
let author = $derived(
  current?.author_agent_id ? detail.agents.find((agent) => agent.id === current.author_agent_id) : undefined,
);

const kinds = options("brief", "diff", "report", "evidence", "log", "note");
const filters = [{ value: "all", label: "All kinds" }, ...kinds];

$effect(() => {
  activeid = focus;
  editing = false;
});

function fresh() {
  name = "";
  kind = "note";
  content = "";
  editing = true;
}

function revise() {
  if (!current) return;
  name = current.name;
  kind = current.kind;
  content = current.content;
  editing = true;
}

function choose(id: string) {
  editing = false;
  if (inspect) inspect({ kind: "material", id });
  else activeid = id;
}

function save() {
  const body = { name: name.trim(), kind, content };
  const id = detail.group.id;
  const version =
    detail.materials.filter((row) => row.name === body.name).reduce((max, row) => Math.max(max, row.version), 0) + 1;
  return store.run(
    "Material saved",
    async (api) => (await api.createMaterial(id, body)).material,
    (): Material => ({ ...body, version, group_id: id, id: store.id(), created_at: at, author_agent_id: null }),
    (data) => {
      store.change({ type: "material_created", data });
      editing = false;
      content = name = "";
      choose(data.id);
    },
  );
}
</script>

{#snippet editor()}
  <Form onsubmit={save}>
    <Grid columns={2}>
      <Field label="Name" bind:value={name} required />
      <Pick label="Kind" bind:value={kind} options={kinds} />
    </Grid>
    <Field label="Content" bind:value={content} multiline rows={10} mono required />
    <Line justify="end">
      <Button size="sm" label="Cancel" kind="ghost" onclick={() => (editing = false)} />
      <Button size="sm" label="Save version" kind="primary" submit disabled={!name.trim()} />
    </Line>
  </Form>
{/snippet}

{#snippet versionbuttons(doc: Material)}
  <Line flow="fold" gap="0.3rem">
    {#each versions as item (item.id)}
      <Button
        size="sm"
        kind={item.id === doc.id ? "primary" : "ghost"}
        label={"v" + item.version}
        onclick={() => (activeid = item.id)}
      />
    {/each}
  </Line>
{/snippet}

{#snippet versionbar(doc: Material)}
  <Line flow="fold" justify="space-between" gap="0.35rem">
    {@render versionbuttons(doc)}
    {#if !locked}
      <Button size="sm" icon="plus" label="Draft revision" onclick={revise} />
    {/if}
  </Line>
{/snippet}

{#snippet docbody(doc: Material)}
  {#if doc.kind === "diff" || doc.kind === "log"}
    <Console label={doc.name + " · v" + doc.version} output={doc.content} />
  {:else}
    <Card compact>
      <Prose text={doc.content} />
    </Card>
  {/if}
{/snippet}

{#snippet docview(doc: Material)}
  <Stack gap="0.75rem">
    <Stack gap="0.25rem">
      <Line flow="fold" gap="0.4rem">
        <Text kind="heading" as="span">{doc.name}</Text>
        <Tag tone="accent">{doc.kind}</Tag>
        <Tag>v{doc.version}</Tag>
      </Line>
      <Text kind="muted">
        {author ? "Authored by " + author.name + " (" + rolelabel(author) + ")" : "Authored by Operator"}
      </Text>
    </Stack>
    {@render versionbar(doc)}
    {@render docbody(doc)}
  </Stack>
{/snippet}

{#snippet listrow(entry: { title: string; items: Material[]; latest: Material })}
  <Row onclick={() => choose(entry.latest.id)}>
    <Line justify="space-between" gap="0.4rem">
      <Text kind="heading" as="span">{entry.title}</Text>
      <Tag>v{entry.latest.version}</Tag>
    </Line>
    <Line flow="fold" gap="0.4rem">
      <Tag tone="accent">{entry.latest.kind}</Tag>
      <Text kind="muted">{entry.items.length} {entry.items.length === 1 ? "version" : "versions"}</Text>
    </Line>
  </Row>
{/snippet}

{#snippet emptyattach()}
  {#if !locked}
    <Button size="sm" label="Attach material" icon="plus" kind="primary" onclick={fresh} />
  {/if}
{/snippet}

{#if editing}
  {@render editor()}
{:else if focus && current}
  {@render docview(current)}
{:else if focus}
  <Empty icon="file" title="Material not found" hint="Choose a material from the group list." />
{:else}
  <Stack gap="0.75rem">
    <Line flow="fold" justify="space-between" gap="0.45rem">
      <Pick label="Kind" bind:value={filter} options={filters} />
      {#if !locked}
        <Button size="sm" kind="primary" icon="plus" label="Attach" onclick={fresh} />
      {/if}
    </Line>
    {#each groups as entry (entry.title)}
      {@render listrow(entry)}
    {:else}
      <Empty icon="file" title="No materials yet" hint="Attach a brief, report or note for the group.">
        {@render emptyattach()}
      </Empty>
    {/each}
  </Stack>
{/if}
