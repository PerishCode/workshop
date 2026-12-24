<script lang="ts">
import { untrack } from "svelte";
import { Modal, Form, Field, Pick, Button, Grid, Note, Line, Text } from "@workshop/components";
import type { Agent, Effort, Group, Harness, Harnessinfo, Tier } from "@workshop/client";
import { options, type Store } from "../store";
import { blankproject, loadproject } from "../project";
import { defaultmodel, harnesslabel, harnessmodels, modelerror, parsetags } from "../format";
import { at } from "../fixture";

let {
  store,
  harnesses = [],
  modal = $bindable(),
  id,
  parentid = "",
  preset,
  select,
}: {
  store: Store;
  harnesses?: Harnessinfo[];
  modal: string;
  id?: string;
  parentid?: string;
  preset?: { name?: string; harness?: Harness; model?: string };
  select: (id: string) => void;
} = $props();

let name = $state(untrack(() => preset?.name ?? ""));
let goal = $state("");
let leader = $state("");
let tags = $state("");
let cwd = $state("");
let repo = $state("");
let branch = $state("");
let templateid = $state("");
let harness = $state<Harness>(untrack(() => preset?.harness ?? "codex"));
let providerid = $state("");
let tier = $state<Tier>("standard");
let model = $state(untrack(() => preset?.model ?? "gpt-6.3-astra"));
let effort = $state<Effort>("medium");
let context = $state("");
let item = $state("");
let target = $state("");
let itemid = $state("");
let checkoutid = $state("");
let error = $state("");
let parent = $state("");
let prompt = $state("");

let open = $derived(!!modal);
let creating = $derived(modal === "group");
let modelnote = $derived(modelerror(harness, model));
let blocked = $derived(!name.trim() || !model.trim() || Boolean(modelnote));
let selected = $derived(store.data.templates.find((row) => row.id === templateid));
let groupitems = $derived(id ? store.data.items.filter((row) => row.group_id === id) : []);
let groupcheckouts = $derived(
  id ? store.data.checkouts.filter((row) => row.group_id === id && row.state !== "retired") : [],
);
let itemoptions = $derived([
  { value: "", label: "None" },
  ...groupitems.map((row) => ({ value: row.id, label: row.key + " · " + row.title })),
]);
let checkoutoptions = $derived([
  { value: "", label: "None" },
  ...groupcheckouts.map((row) => ({ value: row.id, label: row.branch + " (" + row.state + ")" })),
]);
let templates = $derived([
  { value: "", label: creating ? "Default built-in template" : "Custom (no template)" },
  ...store.data.templates.map((row) => ({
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
let parentoptions = $derived([
  { value: "", label: "None (Top-level)" },
  ...store.data.groups
    .filter((row) => !row.parent_group_id && !row.retired_at && row.status === "active")
    .map((row) => ({ value: row.id, label: row.title })),
]);
let seeded = "";

$effect(() => {
  const provider = store.data.providers.find((row) => row.id === providerid);
  if (provider && provider.harness !== harness) providerid = "";
});

$effect(() => {
  if (modal === "agent" && id && store.api) void loadproject(store, id);
});

$effect(() => {
  if (modal !== "group") {
    seeded = "";
    return;
  }
  const key = modal + ":" + parentid;
  if (seeded === key) return;
  seeded = key;
  parent = parentid;
  if (!untrack(() => templateid)) seeddefault();
});

function seeddefault() {
  const base = untrack(() => store.data.templates[0]);
  if (base) {
    harness = base.harness;
    providerid = base.provider_id ?? "";
    tier = base.tier;
    model = base.model;
    effort = base.effort;
    return;
  }
  harness = "codex";
  providerid = "";
  tier = "standard";
  model = "gpt-6.3-astra";
  effort = "medium";
}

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

function applyitem(value: string) {
  itemid = value;
  const found = groupitems.find((row) => row.id === value);
  if (!found) return;
  if (found.checkout_id) checkoutid = found.checkout_id;
  if (!repo.trim() && found.repo_root) repo = found.repo_root;
  if (!branch.trim() && found.base_branch) branch = found.base_branch;
}

function applycheckout(value: string) {
  checkoutid = value;
  const found = groupcheckouts.find((row) => row.id === value);
  if (!found) return;
  if (!repo.trim() && found.repo_root) repo = found.repo_root;
  if (!branch.trim() && found.base_branch) branch = found.base_branch;
}

function applytemplate(value: string) {
  templateid = value;
  const found = store.data.templates.find((row) => row.id === value);
  if (!found) {
    if (creating) seeddefault();
    return;
  }
  harness = found.harness;
  providerid = found.provider_id ?? "";
  tier = found.tier;
  model = found.model;
  effort = found.effort;
  context = found.context;
  if (!creating && !name.trim()) name = found.name;
}

function dismiss() {
  seeded = "";
  modal = "";
  name =
    goal =
    leader =
    tags =
    cwd =
    repo =
    branch =
    item =
    target =
    itemid =
    checkoutid =
    context =
    templateid =
    providerid =
    error =
      "";
  parent = "";
  prompt = "";
  harness = "codex";
  tier = "standard";
  model = "gpt-6.3-astra";
  effort = "medium";
}

function demoleader(groupid: string, usertags: string[]): Agent {
  const chosen = store.data.templates.find((row) => row.id === templateid);
  return {
    id: store.id(),
    group_id: groupid,
    template_id: chosen?.id ?? null,
    name: leader.trim() || "Leader",
    tags: ["system:leader", ...usertags],
    harness,
    tier,
    model: model.trim() || chosen?.model || "gpt-6.3-astra",
    effort,
    context: context.trim() || chosen?.context || null,
    provider_id:
      (harness === "codex" || harness === "pi") && (providerid || chosen?.provider_id)
        ? providerid || chosen?.provider_id || null
        : null,
    cwd: cwd.trim() || null,
    repo_root: repo.trim() || null,
    base_branch: branch.trim() || null,
    created_at: at,
    worktree_path: null,
    branch: null,
    active_lease: store.id(),
    turn_state: "completed",
  };
}

async function creategroup(title: string) {
  const usertags = parsetags(tags);
  const body = {
    title,
    goal: goal.trim() || undefined,
    leader_name: leader.trim() || undefined,
    template_id: templateid || undefined,
    harness,
    tier,
    model: model.trim() || undefined,
    effort,
    context: context.trim() || undefined,
    provider_id: (harness === "codex" || harness === "pi") && providerid ? providerid : undefined,
    parent_group_id: parent || undefined,
    prompt: prompt.trim() || undefined,
    tags: usertags.length ? usertags : undefined,
    cwd: cwd.trim() || undefined,
    repo_root: repo.trim() || undefined,
    base_branch: branch.trim() || undefined,
  };
  const demo = (): { group: Group; leader: Agent } => {
    const groupid = store.id();
    const agent = demoleader(groupid, usertags);
    const group: Group = {
      id: groupid,
      title,
      goal: goal.trim() || null,
      leader_agent_id: agent.id,
      created_at: at,
      updated_at: at,
      status: "active",
      parent_group_id: parent || null,
    };
    return { group, leader: agent };
  };
  const ok = await store.run(
    "Group created",
    async (api) => await api.createGroup(body),
    demo,
    (result) => {
      store.change({ type: "group_changed", data: result.group });
      store.change({ type: "agent_changed", data: result.leader });
      const data = blankproject(result.group, repo.trim() || undefined, branch.trim() || undefined);
      if (!store.api) store.change({ type: "project_changed", data });
      select(result.group.id);
      dismiss();
    },
  );
  if (!ok) error = "Could not create group. Check the template, tags, or working directory.";
}

async function spawnagent(groupid: string, title: string) {
  const usertags = parsetags(tags);
  const linked = groupcheckouts.find((row) => row.id === checkoutid);
  const linkeditem = groupitems.find((row) => row.id === itemid);
  const body = {
    name: title,
    template_id: templateid || undefined,
    tags: usertags.length ? usertags : undefined,
    harness,
    tier,
    model: model.trim(),
    effort,
    context: context.trim() || undefined,
    cwd: cwd.trim() || undefined,
    repo_root: repo.trim() || undefined,
    base_branch: branch.trim() || undefined,
    worktree_item: item.trim() || undefined,
    worktree_target: target.trim() || undefined,
    item_id: itemid || undefined,
    checkout_id: checkoutid || undefined,
    provider_id: (harness === "codex" || harness === "pi") && providerid ? providerid : undefined,
  };
  const demo = (): Agent => ({
    id: store.id(),
    group_id: groupid,
    template_id: templateid || null,
    name: title,
    tags: ["system:worker", ...usertags],
    harness,
    tier,
    model: model.trim(),
    effort,
    context: context.trim() || null,
    cwd: cwd.trim() || null,
    repo_root: repo.trim() || linked?.repo_root || linkeditem?.repo_root || null,
    base_branch: branch.trim() || linked?.base_branch || linkeditem?.base_branch || null,
    created_at: at,
    worktree_path: linked?.worktree_path ?? (item.trim() ? "/worktrees/" + item.trim() : null),
    branch: linked?.branch ?? (target.trim() || null),
    active_lease: store.id(),
    turn_state: "completed",
  });
  const ok = await store.run(
    "Agent spawned",
    async (api) => (await api.spawnAgent(groupid, body)).agent,
    demo,
    (data) => {
      store.change({ type: "agent_changed", data });
      dismiss();
    },
  );
  if (!ok) error = "Could not spawn agent. Check the template, tags, or worktree settings.";
}

async function submit() {
  if (blocked) return;
  const title = name.trim();
  if (creating) await creategroup(title);
  else if (id) await spawnagent(id, title);
}

function toggle(value: boolean) {
  if (!value) dismiss();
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
  {#if harness === "codex" || harness === "pi"}
    <Pick
      label="Provider"
      options={[{ value: "", label: "Default" }, ...providers.map((row) => ({ value: row.id, label: row.name }))]}
      bind:value={providerid}
    />
  {/if}
{/snippet}

{#snippet groupfields()}
  <Field label="Goal (optional)" placeholder="Delivery objective for this group" bind:value={goal} />
  <Pick label="Parent group" options={parentoptions} bind:value={parent} />
  <Field
    label="Initial prompt (optional)"
    placeholder="Charter for the group leader"
    multiline
    rows={3}
    bind:value={prompt}
  />
  <Grid columns={2}>
    <Field label="Leader name (optional)" placeholder="Leader" bind:value={leader} />
    <Pick label="Leader template" options={templates} bind:value={() => templateid, applytemplate} />
  </Grid>
  {#if selected?.description}
    <Text kind="muted">{selected.description}</Text>
  {/if}
  {@render modelcontrols()}
  <Grid columns={2}>
    <Field label="Leader tags (optional)" placeholder="release, triage" bind:value={tags} />
    <Field label="Working directory (optional)" placeholder="Default group workspace" bind:value={cwd} mono />
  </Grid>
{/snippet}

{#snippet agentfields()}
  <Pick label="Template" options={templates} bind:value={() => templateid, applytemplate} />
  {#if selected?.description}
    <Text kind="muted">{selected.description}</Text>
  {/if}
  {@render modelcontrols()}
  <Field label="Tags (optional)" placeholder="verifier, backend" bind:value={tags} />
  <Field label="Agent context (system prompt, optional)" multiline rows={2} bind:value={context} />
  <Grid columns={2}>
    <Pick label="Project item (optional)" options={itemoptions} bind:value={() => itemid, applyitem} />
    <Pick label="Checkout (optional)" options={checkoutoptions} bind:value={() => checkoutid, applycheckout} />
    <Field label="Working directory (optional)" bind:value={cwd} mono />
    <Field label="Repository root (optional)" bind:value={repo} mono />
    <Field label="Worktree item (optional)" bind:value={item} />
    <Field label="Worktree target (optional)" bind:value={target} />
  </Grid>
{/snippet}

<Modal bind:open={() => open, toggle} title={creating ? "New Group" : "Spawn Agent"}>
  {#if open}
    <Form onsubmit={submit}>
      <Field label={creating ? "Group title" : "Agent name"} bind:value={name} required />
      {#if creating}
        {@render groupfields()}
      {:else}
        {@render agentfields()}
      {/if}
      {#if error}
        <Note tone="warn">{error}</Note>
      {/if}
      <Line justify="end">
        <Button label={creating ? "Create Group" : "Spawn Agent"} kind="primary" submit disabled={blocked} />
      </Line>
    </Form>
  {/if}
</Modal>
