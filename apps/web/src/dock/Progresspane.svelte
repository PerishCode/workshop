<script lang="ts">
import { Button, Card, Line, Meter, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Item, Task } from "@workshop/client";
import { labels } from "../lib/project";
import type { view } from "../lib/store";
import { inflight, phaseof, phasetone, progressof, steptone } from "./helpers";

let {
  detail,
  openagent,
}: {
  detail: ReturnType<typeof view>;
  openagent?: (groupid: string, agentid: string) => void;
} = $props();

let tasks = $derived(detail.tasks.filter(inflight));
let linked = $derived(
  detail.items
    .map((item) => ({ item, rows: tasks.filter((task) => task.item_id === item.id) }))
    .filter((entry) => entry.rows.length),
);
let loose = $derived(tasks.filter((task) => !detail.items.some((item) => item.id === task.item_id)));

function owner(task: Task) {
  return detail.agents.find((row) => row.id === task.assignee_agent_id)?.name ?? task.assignee_agent_id;
}

function mark(status: string) {
  if (status === "done") return "✓";
  if (status === "doing") return "●";
  if (status === "blocked") return "!";
  return "○";
}

function live(phase: string) {
  return phase === "working" || phase === "verifying";
}
</script>

{#snippet steps(task: Task)}
  {#each task.steps ?? [] as step (step.id)}
    <Line gap="0.35rem">
      <Tag tone={steptone(step.status)}>{mark(step.status)}</Tag>
      <Text kind={step.status === "done" ? "muted" : "body"}>{step.label}</Text>
    </Line>
  {/each}
{/snippet}

{#snippet assignee(task: Task)}
  <Line gap="0.35rem">
    <Tag tone="accent">{task.kind}</Tag>
    {#if openagent}
      <Button
        size="sm"
        kind="ghost"
        label={owner(task)}
        onclick={() => openagent(detail.group.id, task.assignee_agent_id)}
      />
    {:else}
      <Text kind="muted">{owner(task)}</Text>
    {/if}
  </Line>
{/snippet}

{#snippet taskrow(task: Task)}
  {@const phase = phaseof(task)}
  {@const done = progressof(task)}
  <Card compact mark={phasetone(phase)}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading" as="span">{task.title}</Text>
      <Tag tone={phasetone(phase)} dot={live(phase)} pulse={live(phase)}>{phase}</Tag>
    </Line>
    {#if done !== null}
      <Meter
        label="Progress"
        value={done}
        max={100}
        tone={phase === "blocked" ? "danger" : phase === "done" ? "ok" : "accent"}
      />
    {/if}
    {#if task.status_note}
      <Text kind="muted">{task.status_note}</Text>
    {/if}
    {@render steps(task)}
    {@render assignee(task)}
  </Card>
{/snippet}

{#snippet itemhead(item: Item)}
  <Line flow="fold" gap="0.35rem">
    <Text kind="mono">{item.key}</Text>
    <Text kind="heading" as="span">{item.title}</Text>
    <Tag tone="accent">{labels[item.lane]}</Tag>
  </Line>
{/snippet}

<Stack gap="0.6rem">
  <Rule label={detail.group.title + " · Progress"} />
  {#each linked as entry (entry.item.id)}
    {@render itemhead(entry.item)}
    {#each entry.rows as task (task.id)}
      {@render taskrow(task)}
    {/each}
  {/each}
  {#if loose.length}
    {#if linked.length}
      <Rule label="Unlinked tasks" />
    {/if}
    {#each loose as task (task.id)}
      {@render taskrow(task)}
    {/each}
  {/if}
  {#if !tasks.length}
    <Card compact>
      <Text kind="muted">No active tasks in this group.</Text>
    </Card>
  {/if}
</Stack>
