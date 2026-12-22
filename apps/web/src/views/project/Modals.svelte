<script lang="ts">
import { Button, Field, Form, Grid, Line, Modal, Note, Pick, Stack, Tag, Text } from "@workshop/components";
import type { Checkout, Finish, Item, Itemlane, Itempriority, Project } from "@workshop/client";
import { digest, rolelabel } from "../../lib/format";
import {
  addrepo,
  createitem,
  finishcheckout,
  integrateitem,
  labels,
  lanes,
  opencheckout,
  priorities,
  saveproject,
  updateitem,
  verifyitem,
} from "../../lib/project";
import type { Store, view } from "../../lib/store";

export type Dialog =
  | { kind: "project" }
  | { kind: "repo" }
  | { kind: "item"; item?: Item; lane?: Itemlane }
  | { kind: "checkout"; item: Item }
  | { kind: "finish"; item: Item; checkout: Checkout }
  | { kind: "verify"; item: Item }
  | { kind: "integrate"; item: Item };

let {
  store,
  project,
  detail,
  dialog = $bindable<Dialog | null>(null),
}: {
  store: Store;
  project: Project;
  detail: ReturnType<typeof view>;
  dialog: Dialog | null;
} = $props();

let title = $state("");
let summary = $state("");
let alias = $state("");
let reporoot = $state("");
let branch = $state("main");
let lane = $state<Itemlane>("backlog");
let priority = $state<Itempriority>("p1");
let wave = $state("");
let extref = $state("");
let assignee = $state("");
let target = $state("");
let command = $state("pnpm test");
let passed = $state("true");
let headsha = $state("");
let material = $state("");
let actor = $state("hanyuanxi");
let mergesha = $state("");
let report = $state<Finish | null>(null);
let retain = $state("false");
let busy = $state(false);

let open = $derived(!!dialog);
let repooptions = $derived([
  { value: "", label: "Select repository or enter path below" },
  ...project.repos.map((row) => ({ value: row.repo_root, label: row.alias + " (" + row.default_branch + ")" })),
]);
let agentoptions = $derived([
  { value: "", label: "Unassigned" },
  ...detail.agents
    .filter((row) => !row.retired_at)
    .map((row) => ({ value: row.id, label: row.name + " (" + rolelabel(row) + ")" })),
]);
let materialoptions = $derived([
  { value: "", label: "None" },
  ...detail.materials.map((row) => ({ value: row.id, label: row.name + " v" + row.version })),
]);
const laneoptions = lanes.map((value) => ({ value, label: labels[value] }));
const priorityoptions = priorities.map((value) => ({ value, label: value.toUpperCase() }));
const resultoptions = [
  { value: "true", label: "Passed" },
  { value: "false", label: "Failed" },
];
const retainoptions = [
  { value: "false", label: "Retire worktree after finish" },
  { value: "true", label: "Retain worktree on disk" },
];

$effect(() => {
  const current = dialog;
  if (!current) return;
  report = null;
  if (current.kind === "project") {
    title = project.title;
    summary = project.summary;
  } else if (current.kind === "repo") {
    alias = "";
    reporoot = "";
    branch = "main";
  } else if (current.kind === "item") {
    const row = current.item;
    title = row?.title ?? "";
    summary = row?.summary ?? "";
    lane = row?.lane ?? current.lane ?? "backlog";
    priority = row?.priority ?? "p1";
    wave = row?.wave ?? "";
    extref = row?.external_ref ?? "";
    reporoot = row?.repo_root ?? project.repos[0]?.repo_root ?? "";
    branch = row?.base_branch ?? project.repos[0]?.default_branch ?? "main";
    assignee = row?.assignee_agent_id ?? "";
  } else if (current.kind === "checkout") {
    reporoot = current.item.repo_root ?? project.repos[0]?.repo_root ?? "";
    branch = current.item.base_branch ?? project.repos[0]?.default_branch ?? "main";
    target = current.item.key.toLowerCase();
    assignee = current.item.assignee_agent_id ?? "";
  } else if (current.kind === "finish") {
    retain = "false";
  } else if (current.kind === "verify") {
    const linked = detail.checkouts.find((row) => row.id === current.item.checkout_id);
    command = "pnpm test";
    passed = "true";
    headsha = linked?.head_sha ?? "";
    material = "";
    actor = "hanyuanxi";
  } else if (current.kind === "integrate") {
    const linked = detail.checkouts.find((row) => row.id === current.item.checkout_id);
    branch = linked?.base_branch ?? current.item.base_branch ?? "main";
    mergesha = linked?.head_sha ?? "";
  }
});

function pickrepo(value: string) {
  reporoot = value;
  const found = project.repos.find((row) => row.repo_root === value);
  if (found) branch = found.default_branch;
}

function heading() {
  if (!dialog) return "";
  if (dialog.kind === "project") return "Edit Project";
  if (dialog.kind === "repo") return "Add Repository";
  if (dialog.kind === "item") return dialog.item ? "Edit " + dialog.item.key : "New Project Item";
  if (dialog.kind === "checkout") return "Open Checkout · " + dialog.item.key;
  if (dialog.kind === "finish") return "Finish Checkout · " + dialog.item.key;
  if (dialog.kind === "verify") return "Record Verification · " + dialog.item.key;
  return "Confirm Integration · " + dialog.item.key;
}

function close(value: boolean) {
  if (!value) dialog = null;
}

function submititem(existing?: Item) {
  if (existing) {
    return updateitem(store, existing, {
      title: title.trim(),
      summary: summary.trim(),
      lane,
      priority,
      wave: wave.trim() || null,
      external_ref: extref.trim() || null,
      repo_root: reporoot.trim() || null,
      base_branch: branch.trim() || null,
      assignee_agent_id: assignee || null,
    });
  }
  return createitem(store, project, {
    title: title.trim(),
    summary: summary.trim() || undefined,
    lane,
    priority,
    wave: wave.trim() || undefined,
    external_ref: extref.trim() || undefined,
    repo_root: reporoot.trim() || undefined,
    base_branch: branch.trim() || undefined,
    assignee_agent_id: assignee || undefined,
  });
}

async function submit() {
  if (!dialog || busy) return;
  busy = true;
  let ok = false;
  if (dialog.kind === "project") {
    ok = await saveproject(store, project, { title: title.trim(), summary: summary.trim() });
  } else if (dialog.kind === "repo") {
    ok = await addrepo(store, project, { alias, repo_root: reporoot, default_branch: branch });
  } else if (dialog.kind === "item") {
    ok = await submititem(dialog.item);
  } else if (dialog.kind === "checkout") {
    ok = await opencheckout(store, dialog.item, {
      repo_root: reporoot.trim() || undefined,
      base_branch: branch.trim() || undefined,
      target: target.trim() || undefined,
      owner_agent_id: assignee || undefined,
    });
  } else if (dialog.kind === "verify") {
    ok = await verifyitem(store, dialog.item, {
      command: command.trim(),
      passed: passed === "true",
      head_sha: headsha.trim() || undefined,
      material_id: material || undefined,
      actor: actor.trim() || undefined,
    });
  } else if (dialog.kind === "integrate") {
    ok = await integrateitem(store, dialog.item, {
      target_branch: branch.trim(),
      merge_sha: mergesha.trim(),
    });
  }
  busy = false;
  if (ok) dialog = null;
}

async function runfinish(dry: boolean) {
  if (!dialog || dialog.kind !== "finish" || busy) return;
  busy = true;
  const ok = await finishcheckout(
    store,
    dialog.checkout,
    { dry_run: dry, retain: retain === "true" },
    (result) => (report = result),
  );
  busy = false;
  if (ok && !dry) dialog = null;
}
</script>

{#snippet projectform()}
  <Form onsubmit={submit}>
    <Field label="Project title" bind:value={title} required />
    <Field label="Summary" multiline rows={3} bind:value={summary} />
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label="Save Project" kind="primary" submit {busy} disabled={!title.trim()} />
    </Line>
  </Form>
{/snippet}

{#snippet repoform()}
  <Form onsubmit={submit}>
    <Field label="Repository alias" placeholder="api" bind:value={alias} required />
    <Field label="Repository root" placeholder="/path/to/repo" bind:value={reporoot} mono required />
    <Field label="Default branch" placeholder="main" bind:value={branch} mono required />
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label="Add Repo" kind="primary" submit {busy} disabled={!alias.trim() || !reporoot.trim()} />
    </Line>
  </Form>
{/snippet}

{#snippet itemform(editing: boolean)}
  <Form onsubmit={submit}>
    <Field label="Title" bind:value={title} required />
    <Field label="Summary" multiline rows={2} bind:value={summary} />
    <Grid columns={2}>
      <Pick label="Lane" options={laneoptions} bind:value={lane} />
      <Pick label="Priority" options={priorityoptions} bind:value={priority} />
      <Field label="Wave (optional)" placeholder="W3" bind:value={wave} />
      <Field label="External ref (optional)" placeholder="ISSUE-42" bind:value={extref} mono />
      <Pick label="Tracked repository" options={repooptions} bind:value={() => reporoot, pickrepo} />
      <Pick label="Assignee" options={agentoptions} bind:value={assignee} />
      <Field label="Repository root (optional)" bind:value={reporoot} mono />
      <Field label="Base branch (optional)" bind:value={branch} mono />
    </Grid>
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label={editing ? "Save Item" : "Create Item"} kind="primary" submit {busy} disabled={!title.trim()} />
    </Line>
  </Form>
{/snippet}

{#snippet checkoutform()}
  <Form onsubmit={submit}>
    {#if project.repos.length}
      <Pick label="Tracked repository" options={repooptions} bind:value={() => reporoot, pickrepo} />
    {/if}
    <Grid columns={2}>
      <Field label="Repository root" bind:value={reporoot} mono required />
      <Field label="Base branch" bind:value={branch} mono required />
      <Field label="Target branch" bind:value={target} mono />
      <Pick label="Owner agent" options={agentoptions} bind:value={assignee} />
    </Grid>
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label="Open Checkout" kind="primary" submit {busy} disabled={!reporoot.trim()} />
    </Line>
  </Form>
{/snippet}

{#snippet finishnote(value: Finish)}
  <Note tone="ok">
    <Line flow="fold" gap="0.4rem">
      <Tag tone="ok">{value.outcome}</Tag>
      <Text kind="mono">{digest(value.head_sha)}</Text>
      <Text kind="muted">{value.reference}</Text>
    </Line>
  </Note>
{/snippet}

{#snippet finishview(checkout: Checkout)}
  <Stack gap="0.65rem">
    <Line flow="fold" gap="0.4rem">
      <Tag tone="accent"><Text kind="mono">{checkout.branch}</Text></Tag>
      <Text kind="mono">{checkout.worktree_path}</Text>
    </Line>
    <Pick label="After finish" options={retainoptions} bind:value={retain} />
    {#if report}
      {@render finishnote(report)}
    {/if}
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label="Dry Run" kind="secondary" {busy} onclick={() => runfinish(true)} />
      <Button label="Finish Checkout" kind="danger" {busy} onclick={() => runfinish(false)} />
    </Line>
  </Stack>
{/snippet}

{#snippet verifyform()}
  <Form onsubmit={submit}>
    <Field label="Verification command" placeholder="pnpm test" bind:value={command} mono required />
    <Grid columns={2}>
      <Pick label="Result" options={resultoptions} bind:value={passed} />
      <Field label="Head SHA (optional)" bind:value={headsha} mono />
      <Pick label="Evidence material (optional)" options={materialoptions} bind:value={material} />
      <Field label="Actor" bind:value={actor} />
    </Grid>
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label="Record Verification" kind="primary" submit {busy} disabled={!command.trim()} />
    </Line>
  </Form>
{/snippet}

{#snippet integrateform()}
  <Form onsubmit={submit}>
    <Note tone="warn">
      Human confirmation records the merge SHA, moves the item to Done, and marks its checkout Integrated.
    </Note>
    <Grid columns={2}>
      <Field label="Target branch" bind:value={branch} mono required />
      <Field label="Merge SHA" placeholder="commit sha" bind:value={mergesha} mono required />
    </Grid>
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (dialog = null)} />
      <Button label="Confirm Integration" kind="primary" submit {busy} disabled={!branch.trim() || !mergesha.trim()} />
    </Line>
  </Form>
{/snippet}

<Modal bind:open={() => open, close} title={heading()}>
  {#if dialog?.kind === "project"}
    {@render projectform()}
  {:else if dialog?.kind === "repo"}
    {@render repoform()}
  {:else if dialog?.kind === "item"}
    {@render itemform(Boolean(dialog.item))}
  {:else if dialog?.kind === "checkout"}
    {@render checkoutform()}
  {:else if dialog?.kind === "finish"}
    {@render finishview(dialog.checkout)}
  {:else if dialog?.kind === "verify"}
    {@render verifyform()}
  {:else if dialog?.kind === "integrate"}
    {@render integrateform()}
  {/if}
</Modal>
