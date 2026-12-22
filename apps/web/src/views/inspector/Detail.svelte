<script lang="ts">
import { Card, Stack, Line, Text, Tag, Button, Rule, Grid, Note, Empty, Prose, Icon } from "@workshop/components";
import type { Agent, Post, Snapshot, Turn } from "@workshop/client";
import { postauthor, unwrap } from "../../chat/envelope";
import type { Drill, Panel } from "../../lib/store";
import { cachehit, clock, duration, normusage, percent, tokens, tone, turnms } from "../../lib/format";

let {
  store,
  detail,
  data,
  drill,
  inspect,
}: Panel & {
  data: Snapshot;
  drill: Extract<Drill, { kind: "post" | "turn" }>;
  inspect: (target: Drill) => void;
} = $props();

let post = $derived(drill.kind === "post" ? detail.posts.find((row) => row.id === drill.id) : undefined);
let turn = $derived(drill.kind === "turn" ? detail.turns.find((row) => row.id === drill.id) : undefined);
let template = $derived(turn?.template_id ? data.templates.find((row) => row.id === turn.template_id) : undefined);
let activeagents = $derived(detail.agents.filter((item) => !item.retired_at));

function agentname(agentid: string) {
  return detail.agents.find((item) => item.id === agentid)?.name ?? agentid;
}

function matlabel(key: string) {
  const file = detail.materials.find((value) => value.id === key);
  return file ? file.name + " v" + file.version : key;
}

function cursorof(agentid: string) {
  return detail.cursors.find((item) => item.agent_id === agentid)?.last_seq ?? 0;
}

function unpackpost(row: Post) {
  return unwrap(row.body, {
    origin: row.origin,
    author: postauthor(row, detail.agents),
    event: row.system_event,
    groups: data.groups,
    agents: detail.agents,
    posts: detail.posts,
    secretaryid: data.secretary?.group_id,
    group: detail.group,
  });
}

function unpackturn(row: Turn) {
  return unwrap(row.prompt, {
    origin: row.origin,
    source: row.source_label,
    groups: data.groups,
    agents: detail.agents,
    posts: detail.posts,
    secretaryid: data.secretary?.group_id,
    group: detail.group,
  });
}
</script>

{#snippet readrow(agent: Agent, seq: number)}
  {@const read = cursorof(agent.id)}
  {@const done = read >= seq}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Text>{agent.name}</Text>
    <Line gap="0.35rem">
      <Tag tone={done ? "ok" : "warn"} dot>{done ? "Read" : "Unread"}</Tag>
      {#if !done}
        <Button size="sm" kind="ghost" label="Ack" onclick={() => store.ack(detail.group.id, agent.id, seq)} />
      {/if}
    </Line>
  </Line>
{/snippet}

{#snippet delivery(row: Post)}
  <Rule label="Delivery" />
  <Line flow="fold" gap="0.35rem">
    {#each row.mentions as name}
      <Tag tone="accent">@{name.replace(/^@/, "")}</Tag>
    {/each}
    {#each row.woke_agent_ids as target}
      <Tag tone="ok" dot>Woke {agentname(target)}</Tag>
    {/each}
  </Line>
{/snippet}

{#snippet matrow(key: string)}
  <Button
    size="sm"
    kind="secondary"
    icon="clip"
    label={matlabel(key)}
    onclick={() => inspect({ kind: "material", id: key })}
  />
{/snippet}

{#snippet matlist(keys: string[])}
  <Rule label="Materials" />
  <Stack gap="0.35rem">
    {#each keys as key}
      {@render matrow(key)}
    {/each}
  </Stack>
{/snippet}

{#snippet cursorbox(seq: number)}
  <Card compact>
    <Stack gap="0.45rem">
      {#each activeagents as agent (agent.id)}
        {@render readrow(agent, seq)}
      {:else}
        <Text kind="muted">No agents in group</Text>
      {/each}
    </Stack>
  </Card>
{/snippet}

{#snippet posthead(row: Post)}
  {@const parsed = unpackpost(row)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.35rem">
      <Icon name={parsed.icon} size={14} />
      <Text kind="heading" as="span">{parsed.author}</Text>
      {#if parsed.badge}
        <Tag tone={parsed.tone}>{parsed.badge}</Tag>
      {/if}
      {#each parsed.chips as chip (chip.label)}
        <Tag tone={chip.tone ?? "neutral"}>{chip.label}</Tag>
      {/each}
    </Line>
    <Tag><Text kind="mono">#{row.seq} · {clock(row.created_at)}</Text></Tag>
  </Line>
{/snippet}

{#snippet postview(row: Post)}
  {@const parsed = unpackpost(row)}
  <Stack gap="0.85rem">
    <Card compact>
      {@render posthead(row)}
      <Prose text={parsed.body} />
    </Card>
    {#if row.mentions.length || row.woke_agent_ids.length}
      {@render delivery(row)}
    {/if}
    {#if row.material_ids.length}
      {@render matlist(row.material_ids)}
    {/if}
    <Rule label="Read Cursors" />
    {@render cursorbox(row.seq)}
  </Stack>
{/snippet}

{#snippet metric(label: string, value: string)}
  <Stack gap="0.1rem">
    <Text kind="muted">{label}</Text>
    <Text kind="mono">{value}</Text>
  </Stack>
{/snippet}

{#snippet toolcard(item: { tool: string; detail: string })}
  <Card compact>
    <Line flow="fold" gap="0.4rem">
      <Tag tone="accent"><Text kind="mono">{item.tool}</Text></Tag>
      <Text kind="mono">{item.detail}</Text>
    </Line>
  </Card>
{/snippet}

{#snippet turnprompt(row: Turn)}
  {@const parsed = unpackturn(row)}
  <Rule label="Prompt" />
  <Card compact>
    <Line flow="fold" gap="0.35rem">
      <Icon name={parsed.icon} size={14} />
      <Text kind="heading" as="span">{parsed.author}</Text>
      {#if parsed.badge}
        <Tag tone={parsed.tone}>{parsed.badge}</Tag>
      {/if}
      {#each parsed.chips as chip (chip.label)}
        <Tag tone={chip.tone ?? "neutral"}>{chip.label}</Tag>
      {/each}
    </Line>
    <Prose text={parsed.body} />
  </Card>
{/snippet}

{#snippet turnhead(row: Turn)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Tag tone={tone(row.state)} dot>{row.state}</Tag>
    <Text kind="mono">{duration(turnms(row))} · {clock(row.started_at)}</Text>
  </Line>
{/snippet}

{#snippet turnview(row: Turn)}
  {@const usage = normusage(row.usage, row.harness)}
  {@const hit = cachehit(usage)}
  <Stack gap="0.85rem">
    <Card compact mark={tone(row.state)}>
      {@render turnhead(row)}
      <Grid columns={2}>
        {@render metric("Model", row.model)}
        {@render metric("Template", template?.name ?? row.harness)}
      </Grid>
    </Card>

    <Card compact>
      <Text kind="label">Usage</Text>
      <Grid columns={2}>
        {@render metric("Total", tokens(usage.total))}
        {@render metric("Cache hit", percent(hit))}
        {@render metric("Input", tokens(usage.input))}
        {@render metric("Output", tokens(usage.output))}
      </Grid>
    </Card>

    {#if row.error}
      <Note tone="danger">{row.error}</Note>
    {/if}

    {#if row.prompt}
      {@render turnprompt(row)}
    {/if}

    <Rule label={"Tool Trace (" + row.tools.length + ")"} />
    {#each row.tools as item}
      {@render toolcard(item)}
    {:else}
      <Text kind="muted">No tool calls recorded for this turn.</Text>
    {/each}
  </Stack>
{/snippet}

{#if post}
  {@render postview(post)}
{:else if turn}
  {@render turnview(turn)}
{:else}
  <Empty icon="search" title="Item unavailable" hint="Select a message or turn from the thread." />
{/if}
