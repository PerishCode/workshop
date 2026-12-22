<script lang="ts">
import { Card, Line, Button, Tag, Text, Meter, Note, Field } from "@workshop/components";
import type { Action, Task } from "@workshop/client";
import { options, type Drill, type Panel } from "../store";
import { actions, transition } from "../fixture";
import { groupretired, pulse, tone } from "../format";
import { phaseof, phasetone, progressof, steptone } from "../../dock/helpers";

let {
  store,
  detail,
  task,
  inspect,
}: Panel & {
  task: Task;
  inspect?: (target: Drill) => void;
} = $props();

let verdict = $state("");
let locked = $derived(groupretired(detail.group));
let phase = $derived(phaseof(task));
let done = $derived(progressof(task));
let live = $derived(phase === "working" || phase === "verifying");

function move(action: Action) {
  const note = verdict.trim() || undefined;
  return store.run(
    "Task updated",
    async (api) => (await api.transitionTask(detail.group.id, task.id, { action, verdict: note })).task,
    () => ({ ...transition(task, action), verdict: note ?? task.verdict }),
    (data) => {
      store.change({ type: "task_changed", data });
      if (note) verdict = "";
    },
  );
}

function label(key: string) {
  const file = detail.materials.find((value) => value.id === key);
  return file ? file.name + " v" + file.version : key;
}

function owner(agentid: string) {
  return detail.agents.find((item) => item.id === agentid)?.name ?? agentid;
}

function buttonkind(action: Action): "primary" | "danger" | "ghost" | "secondary" {
  if (action === "verify" || action === "settle") return "primary";
  if (action === "reject") return "danger";
  if (action === "cancel") return "ghost";
  return "secondary";
}
</script>

{#snippet materials()}
  {#each task.material_ids as key}
    {#if inspect}
      <Button
        size="sm"
        kind="ghost"
        icon="clip"
        label={label(key)}
        onclick={() => inspect({ kind: "material", id: key })}
      />
    {:else}
      <Tag>{label(key)}</Tag>
    {/if}
  {/each}
{/snippet}

{#snippet progress()}
  <Line flow="fold" gap="0.35rem">
    <Tag tone={phasetone(phase)} dot={live} pulse={live}>{phase}</Tag>
    {#if task.status_note}
      <Text kind="muted">{task.status_note}</Text>
    {/if}
  </Line>
  {#if done !== null}
    <Meter
      label="Progress"
      value={done}
      max={100}
      tone={phase === "blocked" ? "danger" : phase === "done" ? "ok" : "accent"}
    />
  {/if}
  {#each task.steps ?? [] as step (step.id)}
    <Line gap="0.35rem">
      <Tag tone={steptone(step.status)}>{step.status}</Tag>
      <Text kind={step.status === "done" ? "muted" : "body"}>{step.label}</Text>
    </Line>
  {/each}
{/snippet}

{#snippet controls()}
  <Line flow="fold" gap="0.35rem">
    {#each actions(task) as action}
      <Button size="sm" label={options(action)[0].label} kind={buttonkind(action)} onclick={() => move(action)} />
    {/each}
  </Line>
{/snippet}

<Card compact mark={tone(task.status)}>
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Text kind="heading" as="span">{task.title}</Text>
    <Tag tone={tone(task.status)} dot pulse={pulse(task.status)}>{task.status}</Tag>
  </Line>
  <Line flow="fold" gap="0.35rem">
    <Tag tone="accent">{task.kind}</Tag>
    <Text kind="muted">{owner(task.assignee_agent_id)}</Text>
    {@render materials()}
  </Line>
  {#if task.phase || task.steps?.length}
    {@render progress()}
  {/if}
  {#if task.summary}
    <Text block>{task.summary}</Text>
  {/if}
  {#if task.verdict}
    <Note tone={task.status === "rejected" ? "danger" : "ok"}>{task.verdict}</Note>
  {/if}
  {#if task.repair_budget}
    <Meter
      label="Repairs"
      value={task.repair_count}
      max={task.repair_budget}
      tone={task.repair_count >= task.repair_budget ? "danger" : "accent"}
    />
  {/if}
  {#if !locked && task.status === "submitted"}
    <Field label="Verdict note (optional)" placeholder="Acceptance evidence or rejection reason" bind:value={verdict} />
  {/if}
  {#if !locked && actions(task).length}
    {@render controls()}
  {/if}
</Card>
