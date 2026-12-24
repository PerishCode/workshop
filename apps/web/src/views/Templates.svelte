<script lang="ts">
import { untrack } from "svelte";
import {
  Pane,
  Grid,
  Card,
  Line,
  Stack,
  Text,
  Tag,
  Icon,
  Button,
  Modal,
  Form,
  Field,
  Pick,
  Note,
  Empty,
  Rule,
  telemetryscope,
} from "@workshop/components";
import type {
  Blueprint,
  Effort,
  Harness,
  Harnessinfo,
  Provider,
  Snapshot,
  Template,
  Tier,
  Wireapi,
} from "@workshop/client";
import { options, type Store } from "../lib/store";
import { defaultmodel, harnessicon, harnesslabel, harnessmodels, modelerror } from "../lib/format";

let {
  store,
  data,
  harnesses = [],
  open = $bindable(false),
  editing = $bindable<Template | undefined>(undefined),
}: {
  store: Store;
  data: Snapshot;
  harnesses?: Harnessinfo[];
  open?: boolean;
  editing?: Template;
} = $props();

let name = $state(untrack(() => editing?.name ?? ""));
telemetryscope({ surface: "templates", group_id: null });
let harness = $state<Harness>(untrack(() => editing?.harness ?? "codex"));
let tier = $state<Tier>(untrack(() => editing?.tier ?? "standard"));
let model = $state(untrack(() => editing?.model ?? "gpt-6.3-astra"));
let effort = $state<Effort>(untrack(() => editing?.effort ?? "medium"));
let description = $state(untrack(() => editing?.description ?? ""));
let context = $state(untrack(() => editing?.context ?? ""));
let providerid = $state(untrack(() => editing?.provider_id ?? ""));

let pmodal = $state(false);
let pediting = $state<Provider>();
let pname = $state("");
let pbaseurl = $state("");
let pwireapi = $state<Wireapi>("responses");
let pharness = $state<"codex" | "pi">("codex");
let previousharness = $state<"codex" | "pi">("codex");
let papikey = $state("");

let provideroptions = $derived([
  { value: "", label: harness === "pi" ? "Default (lathe)" : "Default (~/.codex)" },
  ...data.providers.filter((row) => row.harness === harness).map((row) => ({ value: row.id, label: row.name })),
]);
let providerwireoptions = $derived(
  options(...(pharness === "pi" ? ["chat", "responses", "anthropic"] : ["responses", "chat"])),
);
let providerplaceholder = $derived(pharness === "pi" ? "https://api.deepseek.com" : "https://openrouter.ai/api/v1");
let catalog = $derived(harnesses.length ? harnesses : (data.harnesses ?? store.data.harnesses ?? []));
let candidates = $derived(harnessmodels(catalog, harness));
let modeloptions = $derived([
  { value: "", label: "Custom model" },
  ...candidates.map((row) => ({ value: row, label: row })),
]);
let modelnote = $derived(modelerror(harness, model));
let blocked = $derived(!name.trim() || !model.trim() || Boolean(modelnote));

$effect(() => {
  const provider = data.providers.find((row) => row.id === providerid);
  if (provider && provider.harness !== harness) providerid = "";
  if (pharness !== previousharness) {
    pwireapi = pharness === "pi" ? "chat" : "responses";
    previousharness = pharness;
  }
  if (pharness === "pi" && pwireapi === "anthropic") return;
  if (pharness === "codex" && pwireapi === "anthropic") pwireapi = "responses";
});

function providername(id?: string | null) {
  if (!id) return "";
  return data.providers.find((row) => row.id === id)?.name ?? id;
}

function providerlabel(kind: Harness, name: string) {
  return name || (kind === "pi" ? "Default (lathe)" : "Default (~/.codex)");
}

function refcount(id: string) {
  return data.templates.filter((row) => row.provider_id === id).length;
}

function startcreate() {
  editing = undefined;
  name = "";
  harness = "codex";
  tier = "standard";
  model = "gpt-6.3-astra";
  effort = "medium";
  description = "";
  context = "";
  providerid = "";
  open = true;
}

function startedit(row: Template) {
  editing = row;
  name = row.name;
  harness = row.harness;
  tier = row.tier;
  model = row.model;
  effort = row.effort;
  description = row.description ?? "";
  context = row.context;
  providerid = row.provider_id ?? "";
  open = true;
}

function applyharness(value: string) {
  harness = value as Harness;
  const models = harnessmodels(catalog, harness);
  const fallback = defaultmodel(catalog, harness);
  if (!models.includes(model) && fallback) model = fallback;
}

function applymodel(value: string) {
  if (value) model = value;
}

async function submit() {
  if (blocked) return;
  const custom = harness === "codex" || harness === "pi";
  const body: Blueprint = {
    name: name.trim(),
    harness,
    tier,
    model: model.trim(),
    effort,
    description: description.trim(),
    context: context.trim(),
    ...(custom && providerid
      ? { provider_id: providerid }
      : editing
        ? { provider_id: null, clear_provider: true }
        : {}),
  };
  if (await store.saveblueprint(body, editing)) open = false;
}

function startprovider() {
  pediting = undefined;
  pname = "";
  pbaseurl = "";
  pwireapi = "responses";
  pharness = "codex";
  previousharness = pharness;
  papikey = "";
  pmodal = true;
}

function editprovider(row: Provider) {
  pediting = row;
  pname = row.name;
  pbaseurl = row.base_url;
  pwireapi = row.wire_api;
  pharness = row.harness;
  previousharness = pharness;
  papikey = "";
  pmodal = true;
}

async function submitprovider() {
  const clean = papikey.trim();
  const body = {
    name: pname.trim(),
    base_url: pbaseurl.trim(),
    harness: pharness,
    wire_api: pwireapi,
    ...(clean ? { api_key: clean } : {}),
  };
  if (await store.saveprovider(body, pediting)) {
    papikey = "";
    pmodal = false;
  }
}
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.6rem">
    <Stack gap="0.2rem">
      <Line gap="0.5rem">
        <Text kind="title">Agent Templates</Text>
        <Tag>{data.templates.length}</Tag>
      </Line>
      <Text kind="muted">Reusable presets combining harness, model, effort, provider and context.</Text>
    </Stack>
    <Line flow="fold" gap="0.4rem">
      <Button size="sm" icon="plus" kind="secondary" label="New Provider" onclick={startprovider} />
      <Button size="sm" icon="plus" kind="primary" label="New Template" onclick={startcreate} />
    </Line>
  </Line>
{/snippet}

{#snippet provideraction()}
  <Button size="sm" icon="plus" kind="secondary" label="New Provider" onclick={startprovider} />
{/snippet}

{#snippet cardactions(row: Template)}
  <Line flow="fold" gap="0.35rem">
    <Button size="sm" kind="ghost" label="Edit" onclick={() => startedit(row)} />
    {#if !row.builtin}
      <Button size="sm" kind="danger" icon="trash" label="Delete" onclick={() => store.removeblueprint(row)} />
    {/if}
  </Line>
{/snippet}

{#snippet card(row: Template)}
  {@const bound = providername(row.provider_id)}
  <Card mark={row.builtin ? "accent" : "neutral"}>
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Line gap="0.45rem">
        <Icon name={harnessicon(row.harness)} size={16} />
        <Text kind="heading" as="span">{row.name}</Text>
        <Tag>{row.builtin ? "Built-in" : "Custom"}</Tag>
      </Line>
      {@render cardactions(row)}
    </Line>
    <Line flow="fold" gap="0.4rem">
      <Tag><Text kind="mono">{harnesslabel(row.harness)}</Text></Tag>
      <Tag><Text kind="mono">{row.model}</Text></Tag>
      <Tag>{row.tier} · {row.effort}</Tag>
      {#if row.harness === "codex" || row.harness === "pi"}
        <Tag tone={bound ? "accent" : "neutral"}>{providerlabel(row.harness, bound)}</Tag>
      {/if}
    </Line>
    {#if row.description}
      <Text kind="muted" block>{row.description}</Text>
    {/if}
    {#if row.context}
      <Stack gap="0.2rem">
        <Text kind="label">Prompt Context</Text>
        <Text kind="mono" block>{row.context}</Text>
      </Stack>
    {/if}
  </Card>
{/snippet}

{#snippet provideractions(row: Provider, refs: number)}
  <Line flow="fold" gap="0.35rem">
    <Button size="sm" kind="ghost" label="Edit" onclick={() => editprovider(row)} />
    <Button
      size="sm"
      kind="danger"
      icon="trash"
      label="Delete"
      disabled={refs > 0}
      onclick={() => store.removeprovider(row)}
    />
  </Line>
{/snippet}

{#snippet providercard(row: Provider)}
  {@const refs = refcount(row.id)}
  <Card mark="neutral">
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Line gap="0.45rem">
        <Icon name={harnessicon(row.harness)} size={16} />
        <Text kind="heading" as="span">{row.name}</Text>
        <Tag>{harnesslabel(row.harness)}</Tag>
        <Tag>{row.wire_api}</Tag>
      </Line>
      {@render provideractions(row, refs)}
    </Line>
    <Text kind="mono" block>{row.base_url}</Text>
    <Line flow="fold" gap="0.4rem">
      <Tag tone={row.has_api_key ? "ok" : "warn"}>
        {row.api_key_hint ? "Key " + row.api_key_hint : row.has_api_key ? "Key configured" : "No key"}
      </Tag>
      <Tag>{refs} {refs === 1 ? "template" : "templates"}</Tag>
    </Line>
  </Card>
{/snippet}

{#snippet modelcontrols()}
  <Grid columns={2}>
    <Pick label="Harness" options={options("codex", "antigravity", "pi")} bind:value={() => harness, applyharness} />
    <Pick label="Tier" options={options("micro", "light", "standard", "heavy")} bind:value={tier} />
    <Pick label="Effort" options={options("low", "medium", "high", "xhigh")} bind:value={effort} />
    {#if candidates.length}
      <Pick
        label="Model preset"
        options={modeloptions}
        bind:value={() => (candidates.includes(model) ? model : ""), applymodel}
      />
    {/if}
  </Grid>
  <Field label="Model" bind:value={model} required />
  {#if modelnote}
    <Note tone="warn">{modelnote}</Note>
  {/if}
{/snippet}

{#snippet editor()}
  <Form onsubmit={submit}>
    <Field label="Template name" bind:value={name} required />
    {@render modelcontrols()}
    {#if harness === "codex" || harness === "pi"}
      <Pick label="Provider" options={provideroptions} bind:value={providerid} />
    {/if}
    <Field label="Description" placeholder="Catalog summary shown to operators" bind:value={description} />
    <Field
      label="Agent context (system prompt)"
      placeholder="Optional system prompt injected into spawned agents"
      multiline
      rows={3}
      bind:value={context}
    />
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (open = false)} />
      <Button label={editing ? "Save Template" : "Create Template"} kind="primary" submit disabled={blocked} />
    </Line>
  </Form>
{/snippet}

{#snippet providereditor()}
  <Form onsubmit={submitprovider}>
    <Field label="Name" placeholder="OpenRouter" bind:value={pname} required />
    <Pick label="Harness" options={options("codex", "pi")} bind:value={pharness} />
    <Field label="Base URL" mono placeholder={providerplaceholder} bind:value={pbaseurl} required />
    <Pick label="Wire API" options={providerwireoptions} bind:value={pwireapi} />
    <Field
      label="API Key"
      secret
      placeholder={pediting ? "Leave blank to keep existing key" : "sk-..."}
      required={!pediting}
      bind:value={papikey}
    />
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (pmodal = false)} />
      <Button
        label={pediting ? "Save Provider" : "Create Provider"}
        kind="primary"
        submit
        disabled={!pname.trim() || !pbaseurl.trim() || (!pediting && !papikey.trim())}
      />
    </Line>
  </Form>
{/snippet}

{#snippet templatecatalog()}
  {#if data.templates.length}
    <Grid columns={2}>
      {#each data.templates as row (row.id)}
        {@render card(row)}
      {/each}
    </Grid>
  {:else}
    <Empty icon="file" title="No templates" hint="Create a reusable template for spawning agents.">
      <Button label="New Template" icon="plus" kind="primary" onclick={startcreate} />
    </Empty>
  {/if}
{/snippet}

{#snippet providercatalog()}
  <Rule label={"Providers (" + data.providers.length + ")"} action={provideraction} />
  {#if data.providers.length}
    <Grid columns={2}>
      {#each data.providers as row (row.id)}
        {@render providercard(row)}
      {/each}
    </Grid>
  {:else}
    <Empty icon="lock" title="No providers" hint="Configure custom endpoints and API keys for Codex and Lathe agents.">
      <Button label="New Provider" icon="plus" kind="secondary" onclick={startprovider} />
    </Empty>
  {/if}
{/snippet}

<Pane label="Templates" skin="ground" {head}>
  <Stack gap="1.15rem">
    {@render templatecatalog()}
    {@render providercatalog()}
  </Stack>
</Pane>

<Modal bind:open title={editing ? "Edit " + editing.name : "New Template"}>
  {#if open}
    {@render editor()}
  {/if}
</Modal>

<Modal bind:open={pmodal} title={pediting ? "Edit " + pediting.name : "New Provider"}>
  {#if pmodal}
    {@render providereditor()}
  {/if}
</Modal>
