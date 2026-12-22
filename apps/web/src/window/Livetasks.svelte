<script lang="ts">
import { Button, Card, Line, Meter, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Snapshot } from "@workshop/client";
import { livetasks, type Liveentry, phaseof, phasetone, progressof } from "../dock/helpers";

let {
  data,
  scope = "",
  open,
}: {
  data: Snapshot;
  scope?: string;
  open?: (groupid: string, agentid: string) => void;
} = $props();

let rows = $derived(livetasks(data.tasks, data.groups).filter((row) => !scope || row.group.id === scope));

function owner(groupid: string, agentid: string) {
  return data.agents.find((row) => row.group_id === groupid && row.id === agentid)?.name ?? agentid;
}

function live(phase: string) {
  return phase === "working" || phase === "verifying";
}
</script>

{#snippet entry(row: Liveentry)}
  {@const phase = phaseof(row.task)}
  {@const done = progressof(row.task)}
  <Stack gap="0.2rem">
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line flow="fold" gap="0.35rem">
        <Tag>{row.group.title}</Tag>
        <Text kind="heading" as="span">{row.task.title}</Text>
      </Line>
      <Tag tone={phasetone(phase)} dot={live(phase)} pulse={live(phase)}>{phase}</Tag>
    </Line>
    {#if done !== null}
      <Meter label="Progress" value={done} max={100} tone={phase === "blocked" ? "danger" : "accent"} />
    {/if}
    {@render footer(row)}
  </Stack>
{/snippet}

{#snippet footer(row: Liveentry)}
  <Line flow="fold" gap="0.35rem">
    {#if row.task.status_note}
      <Text kind="muted">{row.task.status_note}</Text>
    {/if}
    {#if open}
      <Button
        size="sm"
        kind="ghost"
        label={owner(row.group.id, row.task.assignee_agent_id)}
        onclick={() => open(row.group.id, row.task.assignee_agent_id)}
      />
    {/if}
  </Line>
{/snippet}

<Card compact mark={rows.length ? "accent" : "neutral"}>
  <Rule label="Global Active Tasks" />
  <Stack gap="0.5rem">
    {#each rows.slice(0, 8) as row (row.task.id)}
      {@render entry(row)}
    {:else}
      <Text kind="muted">No tasks in flight across groups.</Text>
    {/each}
  </Stack>
</Card>
