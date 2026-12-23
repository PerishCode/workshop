<script lang="ts">
import type { Agent, Snapshot } from "@workshop/client";
import { Button, Card, Empty, Icon, Line, Rule, Tag, Text } from "@workshop/components";
import Retire from "../../lib/components/Retire.svelte";
import {
  active,
  ctxlabel,
  datetime,
  groupretired,
  harnessicon,
  isleader,
  pulse,
  tagsign,
  tagtone,
  tone,
  usertags,
} from "../../lib/format";
import type { Panel, Store } from "../../lib/store";

let {
  store,
  detail,
  snap,
  retired = $bindable(false),
  openagent,
  add,
}: {
  store: Store;
  detail: Panel["detail"];
  snap: Snapshot;
  retired?: boolean;
  openagent: (agentid: string) => void;
  add: () => void;
} = $props();

let retiring = $state<Agent | null>(null);
let pruning = $state(false);
let latest = $derived(detail.posts.at(-1)?.seq ?? 0);
let locked = $derived(groupretired(detail.group));
let activeagents = $derived(detail.agents.filter((row) => !row.retired_at));
let finishedagents = $derived(
  activeagents.filter((row) => {
    const tasks = detail.tasks.filter((task) => task.assignee_agent_id === row.id);
    return (
      !isleader(row) &&
      !active(row.turn_state) &&
      !row.tags.some((tag) => tag.startsWith("secretary:") || tag === "persistent" || tag === "standing") &&
      tasks.length > 0 &&
      tasks.every((task) => task.status === "settled" || task.status === "cancelled")
    );
  }),
);
let retiredagents = $derived(detail.agents.filter((row) => !!row.retired_at));

function cursorof(agentid: string) {
  return detail.cursors.find((item) => item.agent_id === agentid)?.last_seq ?? 0;
}

function unread(agentid: string) {
  return Math.max(0, latest - cursorof(agentid));
}
</script>

{#snippet spawnaction()}
  <Button size="sm" kind="ghost" icon="plus" label="Spawn" onclick={add} />
{/snippet}

{#snippet retiredaction()}
  <Button size="sm" kind="ghost" label={retired ? "Hide" : "Show"} onclick={() => (retired = !retired)} />
{/snippet}

{#snippet pruneaction()}
  <Button
    size="sm"
    kind="ghost"
    label={"Prune finished (" + finishedagents.length + ")"}
    disabled={pruning}
    onclick={async () => {
      if (pruning) return;
      pruning = true;
      try {
        await store.api?.pruneagents(detail.group.id, { "dry_run": false });
        store.resync(latest);
      } finally {
        pruning = false;
      }
    }}
  />
{/snippet}

{#snippet crewaction()}
  <Line gap="0.4rem">
    {@render spawnaction()}
    {#if finishedagents.length}
      {@render pruneaction()}
    {/if}
  </Line>
{/snippet}

{#snippet crewmeta(agent: Agent, ctx: string)}
  <Line flow="fold" gap="0.4rem">
    <Text kind="mono">{agent.model}</Text>
    {#if ctx}
      <Tag>{ctx}</Tag>
    {/if}
    {#if agent.branch}
      <Line gap="0.2rem">
        <Icon name="branch" size={12} />
        <Text kind="mono">{agent.branch}</Text>
      </Line>
    {/if}
  </Line>
{/snippet}

{#snippet crewactions(agent: Agent, read: number, pending: number, state: string)}
  <Line flow="fold" gap="0.3rem">
    {#if pending && !locked}
      <Button
        size="sm"
        kind="ghost"
        label={"Ack " + pending}
        onclick={() => store.ack(detail.group.id, agent.id, latest)}
      />
    {:else if latest > 0}
      <Text kind="mono">#{read}/{latest}</Text>
    {:else if active(state)}
      <Text kind="muted">Active</Text>
    {/if}
    {#if !isleader(agent) && !locked}
      <Button size="sm" kind="ghost" label="Retire" onclick={() => (retiring = agent)} />
    {/if}
  </Line>
{/snippet}

{#snippet agenttag(tag: string)}
  {@const icon = tagsign(tag)}
  {#if icon}
    <Tag tone={tagtone(tag)} {icon} title={tag} />
  {:else}
    <Tag tone={tagtone(tag)}>{tag}</Tag>
  {/if}
{/snippet}

{#snippet crewfoot(agent: Agent, read: number, pending: number, state: string)}
  {@const role = isleader(agent) ? "system:leader" : "system:worker"}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.3rem">
      {@render agenttag(role)}
      {#each usertags(agent.tags).slice(0, 4) as tag}
        {@render agenttag(tag)}
      {/each}
    </Line>
    {@render crewactions(agent, read, pending, state)}
  </Line>
{/snippet}

{#snippet crewcard(agent: Agent)}
  {@const read = cursorof(agent.id)}
  {@const pending = unread(agent.id)}
  {@const state = agent.active_lease ? agent.turn_state : "stopped"}
  {@const ctx = ctxlabel(snap.usage[agent.id])}
  <Card compact mark={pending ? "warn" : tone(state)}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line gap="0.35rem">
        <Icon name={harnessicon(agent.harness)} size={13} />
        <Button size="sm" kind="ghost" label={agent.name} onclick={() => openagent(agent.id)} />
      </Line>
      <Tag tone={tone(state)} dot={!!agent.active_lease} pulse={pulse(state)}>{state.replace("_", " ")}</Tag>
    </Line>
    {@render crewmeta(agent, ctx)}
    {@render crewfoot(agent, read, pending, state)}
  </Card>
{/snippet}

{#snippet retiredcard(agent: Agent)}
  <Card compact onclick={() => openagent(agent.id)} label={"Inspect " + agent.name}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line gap="0.35rem">
        <Icon name={harnessicon(agent.harness)} size={13} />
        <Text kind="heading" as="span">{agent.name}</Text>
      </Line>
      <Tag tone="neutral">{agent.harness}</Tag>
    </Line>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="mono">{agent.retired_at ? datetime(agent.retired_at) : ""}</Text>
      <Tag>Read-only</Tag>
    </Line>
    {#if agent.retire_reason}
      <Text block kind="muted">{agent.retire_reason}</Text>
    {/if}
  </Card>
{/snippet}

<Rule label="Active Crew" action={locked ? undefined : crewaction} />
{#each activeagents as agent (agent.id)}
  {@render crewcard(agent)}
{:else}
  <Empty icon="seat" title="No runtime agents" hint="Spawn an agent to start working in this group.">
    {#if !locked}
      <Button size="sm" kind="primary" icon="plus" label="Spawn Agent" onclick={add} />
    {/if}
  </Empty>
{/each}
{#if retiredagents.length}
  <Rule label={"Retired Sessions (" + retiredagents.length + ")"} action={retiredaction} />
  {#if retired}
    {#each retiredagents as agent (agent.id)}
      {@render retiredcard(agent)}
    {/each}
  {/if}
{/if}

<Retire {store} bind:agent={retiring} />
