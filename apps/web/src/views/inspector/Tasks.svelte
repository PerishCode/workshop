<script lang="ts">
import { Empty, Form, Field, Line, Stack, Button, Pick, Modal, Segment, Grid } from "@workshop/components";
import { groupretired, rolelabel } from "../../lib/format";
import type { Task, Taskkind } from "@workshop/client";
import { options, type Drill, type Panel } from "../../lib/store";
import { at } from "../../lib/fixture";
import Taskcard from "../../lib/components/Taskcard.svelte";

let {
  store,
  detail,
  inspect,
}: Panel & {
  inspect?: (target: Drill) => void;
} = $props();

let id = $derived(detail.group.id);
let title = $state("");
let summary = $state("");
let assignee = $state("");
let kind = $state<Taskkind>("implement");
let budget = $state("2");
let link = $state("");
let scope = $state("all");
let modal = $state(false);
let locked = $derived(groupretired(detail.group));

let visible = $derived(
  detail.tasks.filter((row) => {
    const done = row.status === "settled" || row.status === "cancelled";
    return scope === "active" ? !done : scope === "closed" ? done : true;
  }),
);

let assignees = $derived([
  { value: "", label: "Choose runtime agent" },
  ...detail.agents
    .filter((row) => !row.retired_at)
    .map((row) => ({ label: row.name + " (" + rolelabel(row) + ")", value: row.id })),
]);

let attachments = $derived([
  { label: "None", value: "" },
  ...detail.materials.map((row) => ({ label: row.name + " v" + row.version, value: row.id })),
]);

function assign() {
  const repairbudget = Math.max(0, Number.parseInt(budget, 10) || 2);
  const task = {
    kind,
    title: title.trim(),
    summary: summary.trim(),
    assignee_agent_id: assignee,
    repair_budget: repairbudget,
    material_ids: link ? [link] : [],
  };
  return store.run(
    "Task assigned",
    async (api) => (await api.createTask(id, task)).task,
    (): Task => ({
      ...task,
      id: store.id(),
      group_id: id,
      issuer_agent_id: null,
      status: "open",
      repair_count: 0,
      verdict: null,
      created_at: at,
      updated_at: at,
    }),
    (data) => {
      store.change({ type: "task_changed", data });
      title = summary = link = "";
      modal = false;
    },
  );
}
</script>

{#snippet assignform()}
  <Form onsubmit={assign}>
    <Field label="Task title" bind:value={title} required />
    <Field label="Summary" multiline rows={3} bind:value={summary} required />
    <Grid columns={2}>
      <Pick
        label="Kind"
        options={options("implement", "verify", "repair", "decide", "investigate")}
        bind:value={kind}
      />
      <Pick label="Assignee" bind:value={assignee} options={assignees} />
      <Pick label="Attach material" bind:value={link} options={attachments} />
      <Field label="Repair budget" bind:value={budget} />
    </Grid>
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (modal = false)} />
      <Button kind="primary" label="Assign Task" disabled={!assignee || !title.trim()} submit />
    </Line>
  </Form>
{/snippet}

<Stack gap="0.75rem">
  <Line flow="fold" justify="space-between" gap="0.45rem">
    <Segment label="Task filter" bind:value={scope} options={options("all", "active", "closed")} />
    {#if !locked}
      <Button size="sm" kind="primary" icon="plus" label="Assign" onclick={() => (modal = true)} />
    {/if}
  </Line>
  {#each visible as row (row.id)}
    <Taskcard {store} {detail} task={row} {inspect} />
  {:else}
    <Empty icon="check" title="No tasks yet" hint="Assign a task to track delivery and verification.">
      {#if !locked}
        <Button size="sm" label="Assign Task" icon="plus" kind="primary" onclick={() => (modal = true)} />
      {/if}
    </Empty>
  {/each}
</Stack>

{#if !locked}
  <Modal bind:open={modal} title="Assign task">
    {#if modal}
      {@render assignform()}
    {/if}
  </Modal>
{/if}
