<script lang="ts">
import { untrack } from "svelte";
import { Modal, Form, Field, Pick, Grid, Line, Button, Note, Text } from "@workshop/components";
import type { Agent, Effort, Harness, Harnessinfo, Template, Tier } from "@workshop/client";
import { options, type Store } from "../store";
import { defaultmodel, harnesslabel, harnessmodels, modelerror } from "../format";

let {
  store,
  agent,
  templates = [],
  harnesses = [],
  open = $bindable(false),
}: {
  store: Store;
  agent: Agent;
  templates?: Template[];
  harnesses?: Harnessinfo[];
  open: boolean;
} = $props();

let templateid = $state(untrack(() => agent.template_id ?? ""));
let harness = $state<Harness>(untrack(() => agent.harness));
let providerid = $state(untrack(() => agent.provider_id ?? ""));
let tier = $state<Tier>(untrack(() => agent.tier));
let model = $state(untrack(() => agent.model));
let effort = $state<Effort>(untrack(() => agent.effort));
let context = $state(untrack(() => agent.context ?? ""));
let cwd = $state(untrack(() => agent.cwd ?? ""));

let live = $derived(!!agent.active_lease);
let selected = $derived(templates.find((row) => row.id === templateid));
let presets = $derived([
  { value: "", label: "Keep current / Custom" },
  ...templates.map((row) => ({
    value: row.id,
    label: row.name + " · " + harnesslabel(row.harness) + " / " + row.model,
  })),
]);
let providers = $derived(store.data.providers.filter((row) => row.harness === harness));
let catalog = $derived(harnesses.length ? harnesses : (store.data.harnesses ?? []));
let candidates = $derived(harnessmodels(catalog, harness));
let modeloptions = $derived([
  { value: "", label: "Custom model" },
  ...candidates.map((row) => ({ value: row, label: row })),
]);
let modelnote = $derived(modelerror(harness, model));
let blocked = $derived(!model.trim() || Boolean(modelnote));

$effect(() => {
  const provider = store.data.providers.find((row) => row.id === providerid);
  if (provider && provider.harness !== harness) providerid = "";
});

function applyharness(value: string) {
  harness = value as Harness;
  if (selected && selected.harness !== harness) templateid = "";
  const models = harnessmodels(catalog, harness);
  const fallback = defaultmodel(catalog, harness);
  if (!models.includes(model) && fallback) model = fallback;
}

function applymodel(value: string) {
  if (value) model = value;
}

function applytemplate(value: string) {
  templateid = value;
  const found = templates.find((row) => row.id === value);
  if (!found) return;
  harness = found.harness;
  tier = found.tier;
  model = found.model;
  effort = found.effort;
  context = found.context;
  providerid = found.provider_id ?? "";
}

$effect(() => {
  if (!open) return;
  templateid = agent.template_id ?? "";
  harness = agent.harness;
  tier = agent.tier;
  model = agent.model;
  effort = agent.effort;
  context = agent.context ?? "";
  providerid = agent.provider_id ?? "";
  cwd = agent.cwd ?? "";
});

async function submit() {
  if (blocked) return;
  const body = {
    template_id: templateid || undefined,
    harness,
    tier,
    model: model.trim(),
    effort,
    context: context.trim() || undefined,
    cwd: cwd.trim() || undefined,
    ...(providerid
      ? { provider_id: providerid }
      : agent.provider_id
        ? { provider_id: null, clear_provider: true }
        : {}),
  };
  if (await store.rebind(agent, body)) open = false;
}
</script>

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

{#snippet form()}
  <Form onsubmit={submit}>
    <Pick label="Template" options={presets} bind:value={() => templateid, applytemplate} />
    {#if selected?.description}
      <Text kind="muted">{selected.description}</Text>
    {/if}
    {@render modelcontrols()}
    {#if harness === "codex" || harness === "pi"}
      <Pick
        label="Provider"
        options={[{ value: "", label: "Default" }, ...providers.map((row) => ({ value: row.id, label: row.name }))]}
        bind:value={providerid}
      />
    {/if}
    <Field label="Agent context (system prompt, optional)" multiline rows={2} bind:value={context} />
    <Field label="Working directory (optional)" bind:value={cwd} mono />
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (open = false)} />
      <Button
        label={live ? "Apply & Restart" : "Start Agent"}
        icon="refresh"
        kind="primary"
        submit
        disabled={blocked}
      />
    </Line>
  </Form>
{/snippet}

<Modal bind:open title={(live ? "Configure " : "Start ") + agent.name}>
  {#if open}
    {@render form()}
  {/if}
</Modal>
