<script lang="ts">
import { Card, Stack, Line, Text, Tag, Button, Rule, Grid, Icon, Row, Empty, Note } from "@workshop/components";
import type { Agent, Snapshot, Turn } from "@workshop/client";
import type { Drill, Panel } from "../../lib/store";
import {
  cachehit,
  clock,
  ctxlabel,
  datetime,
  duration,
  groupretired,
  harnessicon,
  isleader,
  normusage,
  path,
  percent,
  pulse,
  sumusage,
  systags,
  tagsign,
  tagtone,
  tokens,
  tone,
  turnms,
  usertags,
  type Tone,
} from "../../lib/format";
import { previewtext } from "../../chat/envelope";
import Rebind from "../../lib/components/Rebind.svelte";
import Retire from "../../lib/components/Retire.svelte";
import Tags from "../../lib/components/Tags.svelte";
import Taskcard from "../../lib/components/Taskcard.svelte";

let {
  store,
  detail,
  data,
  agent,
  tab = "session",
  drill,
  inspect,
}: Panel & {
  data: Snapshot;
  agent: Agent;
  tab: string;
  drill: Drill | null;
  inspect: (target: Drill) => void;
} = $props();

let rebinding = $state(false);
let tagging = $state(false);
let stopping = $state(false);
let retiring = $state<Agent | null>(null);

let retired = $derived(Boolean(agent.retired_at) || groupretired(detail.group));
let currentlease = $derived(detail.leases.find((row) => row.id === agent.active_lease));
let template = $derived(agent.template_id ? data.templates.find((row) => row.id === agent.template_id) : undefined);
let dir = $derived(agent.worktree_path ?? agent.cwd ?? agent.repo_root);
let phase = $derived(retired ? "retired" : agent.active_lease ? agent.turn_state : "stopped");
let turns = $derived([...detail.turns.filter((row) => row.agent_id === agent.id)].reverse());
let tasks = $derived(detail.tasks.filter((row) => row.assignee_agent_id === agent.id));

let totals = $derived.by(() => {
  const sum = sumusage(turns);
  const latest = data.usage[agent.id];
  if (sum.total === 0 && latest) {
    const fixed = normusage(latest, agent.harness);
    return { ...fixed, hit: cachehit(fixed) };
  }
  return sum;
});

let context = $derived.by(() => {
  const live = ctxlabel(data.usage[agent.id]);
  if (live) return live;
  for (const turn of turns) {
    const label = ctxlabel(turn.usage);
    if (label) return label;
  }
  return "";
});

async function stop() {
  if (!agent.active_lease || stopping) return;
  stopping = true;
  await store.stop(agent);
  stopping = false;
}

function preview(text: string) {
  return previewtext(text, 64) || "(No prompt recorded)";
}

function retirednote(item: Agent) {
  if (!item.retired_at && groupretired(detail.group)) return "Group retired · Read-only";
  const when = item.retired_at ? datetime(item.retired_at) : "";
  const parts = ["Session retired"];
  if (when) parts.push(when);
  if (item.retire_reason) parts.push(item.retire_reason);
  return parts.join(" · ");
}
</script>

{#snippet tagaction()}
  {#if !retired}
    <Button size="sm" kind="ghost" label="Edit" onclick={() => (tagging = true)} />
  {/if}
{/snippet}

{#snippet sessiongrid()}
  <Grid columns={2}>
    <Stack gap="0.1rem">
      <Text kind="muted">Model</Text>
      <Text kind="mono">{agent.model}</Text>
    </Stack>
    <Stack gap="0.1rem">
      <Text kind="muted">Tier / Effort</Text>
      <Text kind="mono">{agent.tier} · {agent.effort}</Text>
    </Stack>
    <Stack gap="0.1rem">
      <Text kind="muted">Lease</Text>
      <Text kind="mono">{retired ? "Retired" : currentlease ? "L" + currentlease.generation : "Stopped"}</Text>
    </Stack>
    <Stack gap="0.1rem">
      <Text kind="muted">Workspace</Text>
      <Text kind="mono">{agent.branch ?? (dir ? path(dir) : "Group dir")}</Text>
    </Stack>
  </Grid>
{/snippet}

{#snippet sessionops()}
  {#if retired}
    <Note>
      <Text>{retirednote(agent)}</Text>
    </Note>
  {:else}
    <Line flow="fold" gap="0.4rem">
      <Button
        size="sm"
        icon="refresh"
        kind={agent.active_lease ? "secondary" : "primary"}
        label={agent.active_lease ? "Configure" : "Start"}
        onclick={() => (rebinding = true)}
      />
      {#if agent.active_lease}
        <Button size="sm" icon="close" kind="danger" label="Stop" busy={stopping} onclick={stop} />
      {/if}
      {#if !isleader(agent)}
        <Button size="sm" kind="ghost" label="Retire" onclick={() => (retiring = agent)} />
      {/if}
    </Line>
  {/if}
{/snippet}

{#snippet sessionhead()}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line gap="0.35rem">
      <Icon name={harnessicon(agent.harness)} size={14} />
      <Text kind="heading" as="span">{template?.name ?? agent.harness}</Text>
    </Line>
    <Tag tone={tone(phase)} dot={!!agent.active_lease} pulse={pulse(phase)}>{phase.replace("_", " ")}</Tag>
  </Line>
{/snippet}

{#snippet tagbadge(tag: string, fallback: Tone = "neutral")}
  {@const icon = tagsign(tag)}
  {#if icon}
    <Tag tone={tagtone(tag)} {icon} title={tag} />
  {:else}
    <Tag tone={fallback}>{tag}</Tag>
  {/if}
{/snippet}

{#snippet sessiontab()}
  <Stack gap="0.8rem">
    <Card compact>
      {@render sessionhead()}
      {@render sessiongrid()}
      {@render sessionops()}
    </Card>

    <Rule label="Tags" action={tagaction} />
    <Line flow="fold" gap="0.35rem">
      {#each systags(agent.tags) as tag}
        {@render tagbadge(tag, isleader(agent) ? "accent" : "neutral")}
      {/each}
      {#each usertags(agent.tags) as tag}
        {@render tagbadge(tag)}
      {:else}
        <Text kind="muted">No custom tags</Text>
      {/each}
    </Line>

    {#if agent.context}
      <Rule label="Context" />
      <Card compact>
        <Text block kind="muted">{agent.context}</Text>
      </Card>
    {/if}
  </Stack>
{/snippet}

{#snippet turnrow(turn: Turn)}
  <Row
    active={drill?.kind === "turn" && drill.id === turn.id}
    mark={tone(turn.state)}
    onclick={() => inspect({ kind: "turn", id: turn.id })}
  >
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Tag tone={tone(turn.state)} dot>{turn.state}</Tag>
      <Text kind="mono">{tokens(turn.usage.total)} tok · {duration(turnms(turn))}</Text>
    </Line>
    <Text block>{preview(turn.prompt)}</Text>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="mono">{turn.model}</Text>
      <Text kind="mono">{clock(turn.started_at)}</Text>
    </Line>
  </Row>
{/snippet}

{#snippet metric(label: string, value: string)}
  <Stack gap="0.1rem">
    <Text kind="muted">{label}</Text>
    <Text kind="mono">{value}</Text>
  </Stack>
{/snippet}

{#snippet usagemetrics()}
  <Grid columns={2}>
    {@render metric("Total", tokens(totals.total))}
    {@render metric("Cache hit", percent(totals.hit))}
    {@render metric("Input", tokens(totals.input))}
    {@render metric("Output", tokens(totals.output))}
    {#if context}
      {@render metric("Context", context.replace(/^ctx /, ""))}
    {/if}
  </Grid>
{/snippet}

{#snippet usagetab()}
  <Stack gap="0.8rem">
    <Card compact>
      <Text kind="label">Token Usage</Text>
      {@render usagemetrics()}
    </Card>

    <Rule label={"Turns (" + turns.length + ")"} />
    {#each turns as turn (turn.id)}
      {@render turnrow(turn)}
    {:else}
      <Empty icon="clock" title="No turns yet" hint="Send a message to record turn usage and tool traces." />
    {/each}
  </Stack>
{/snippet}

{#snippet taskstab()}
  <Stack gap="0.75rem">
    {#each tasks as row (row.id)}
      <Taskcard {store} {detail} task={row} {inspect} />
    {:else}
      <Empty icon="check" title="No assigned tasks" hint="Tasks assigned to this agent will appear here." />
    {/each}
  </Stack>
{/snippet}

{#if tab === "usage"}
  {@render usagetab()}
{:else if tab === "tasks"}
  {@render taskstab()}
{:else}
  {@render sessiontab()}
{/if}

{#if !retired}
  <Rebind {store} {agent} templates={data.templates} bind:open={rebinding} />
  <Tags {store} {agent} bind:open={tagging} />
  <Retire {store} bind:agent={retiring} />
{/if}
