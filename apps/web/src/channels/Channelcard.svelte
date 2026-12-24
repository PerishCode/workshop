<script lang="ts">
import type { Channelmetric, Channelrule, Circuitmode } from "@workshop/client";
import { Button, Card, Grid, Icon, Line, Note, Rule, Segment, Stack, Tag, Text } from "@workshop/components";
import { tokens } from "../lib/format";
import {
  circuitlabel,
  circuitoptions,
  circuittone,
  droptone,
  filteredcount,
  admittedcount,
  droppedcount,
  healthlabel,
  healthmark,
  kindicon,
  ruleaction,
  rulematch,
} from "./metrics";

let {
  channel,
  rules = [],
  rulesunavailable = false,
  busy = false,
  oncircuit,
  ontoggle,
}: {
  channel: Channelmetric;
  rules?: Channelrule[];
  rulesunavailable?: boolean;
  busy?: boolean;
  oncircuit: (id: string, mode: Circuitmode) => void;
  ontoggle: (channel: Channelmetric) => void;
} = $props();

let mark = $derived(healthmark(channel.status, channel.connected));
let label = $derived(healthlabel(channel.status, channel.connected));
let paused = $derived(channel.status === "paused");
let admitted = $derived(admittedcount(channel.funnel));
let filtered = $derived(filteredcount(channel.funnel));
let dropped = $derived(droppedcount(channel.funnel));
let messageapplied = $derived(channel.deliveries.message_applied ?? channel.deliveries.applied);
let messagepending = $derived(channel.deliveries.message_pending ?? channel.deliveries.pending);
let messagefailed = $derived(channel.deliveries.message_failed ?? channel.deliveries.failed);
let messageunknown = $derived(channel.deliveries.message_unknown ?? channel.deliveries.unknown);
let ephemeralapplied = $derived(channel.deliveries.ephemeral_applied ?? 0);
let billable = $derived(channel.attribution.billable_tokens ?? channel.attribution.total_tokens);
let turns = $derived(channel.attribution.turns);

function pickcircuit(next?: string) {
  if (!next || next === channel.circuit_mode) return;
  oncircuit(channel.id, next as Circuitmode);
}
</script>

{#snippet top()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.45rem">
      <Icon name={kindicon(channel.kind)} size={18} />
      <Text kind="heading" as="span">{channel.name}</Text>
      <Tag>{channel.kind}</Tag>
      <Tag tone={mark} dot pulse={channel.connected}>{label}</Tag>
    </Line>
    <Button
      size="sm"
      icon={paused ? "play" : "pause"}
      label={paused ? "Resume" : "Pause"}
      kind={paused ? "primary" : "secondary"}
      {busy}
      onclick={() => ontoggle(channel)}
    />
  </Line>
{/snippet}

{#snippet funnelblock()}
  <Rule label="Inbound Messages" />
  <Line flow="fold" gap="0.3rem">
    <Tag tone="accent">{admitted} admitted</Tag>
    <Tag>{filtered} ignored (unrouted/static)</Tag>
    <Tag tone={dropped ? droptone(dropped) : "neutral"}>{dropped} shed/blocked</Tag>
  </Line>
{/snippet}

{#snippet rulerow(rule: Channelrule)}
  <Line flow="fold" gap="0.35rem">
    <Tag tone={rule.enabled ? "ok" : "neutral"}>P{rule.priority}</Tag>
    <Text kind="mono">{rulematch(rule)}</Text>
    <Tag tone="accent">{ruleaction(rule)}</Tag>
  </Line>
{/snippet}

{#snippet rulelist()}
  {#if rulesunavailable}
    <Text kind="muted">0-token rules endpoint unavailable on this daemon.</Text>
  {:else if rules.length === 0}
    <Text kind="muted">No 0-token admission rules configured.</Text>
  {:else}
    <Stack gap="0.25rem">
      {#each rules as rule (rule.id)}
        {@render rulerow(rule)}
      {/each}
    </Stack>
  {/if}
{/snippet}

{#snippet circuitblock()}
  <Rule label="Circuit Breaker & 0-Token Rules" />
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.35rem">
      <Tag tone={circuittone(channel.circuit_mode)}>
        <Icon name="shield" size={12} />
        {circuitlabel(channel.circuit_mode)}
      </Tag>
      <Tag tone="neutral">Quota floor {Math.round(channel.quota_floor_pct)}%</Tag>
      <Tag tone="neutral">{rules.length} {rules.length === 1 ? "rule" : "rules"}</Tag>
    </Line>
    <Segment
      label={`Circuit mode for ${channel.name}`}
      options={circuitoptions}
      bind:value={() => channel.circuit_mode, pickcircuit}
    />
  </Line>
  {@render rulelist()}
{/snippet}

{#snippet deliverycard()}
  <Card compact mark={messageunknown || messagefailed ? "danger" : messagepending ? "warn" : "ok"}>
    <Text kind="label">Outbound Replies</Text>
    <Line flow="fold" gap="0.3rem">
      <Tag tone="ok">{messageapplied} replies</Tag>
      <Tag>{ephemeralapplied} live-card updates</Tag>
      <Tag tone={messagepending ? "accent" : "neutral"}>{messagepending} pending</Tag>
      <Tag tone={messagefailed ? "danger" : "neutral"}>{messagefailed} failed</Tag>
      {#if channel.deliveries.failed !== messagefailed}
        <Tag tone="danger">{channel.deliveries.failed} total failures</Tag>
      {/if}
      <Tag tone={messageunknown ? "danger" : "neutral"} dot={messageunknown > 0}> {messageunknown} unknown </Tag>
    </Line>
    {#if messageunknown > 0}
      <Note tone="warn">Unknown delivery outcomes cannot be blindly retried — inspect before resending.</Note>
    {/if}
  </Card>
{/snippet}

{#snippet attributioncard()}
  <Card compact mark="accent">
    <Text kind="label">Channel Cost (Billable)</Text>
    <Text kind="metric">{tokens(billable)} billable</Text>
    <Line flow="fold" gap="0.3rem">
      <Tag tone="accent">{turns} LLM turns</Tag>
      <Tag>In {tokens(channel.attribution.input_tokens)}</Tag>
      <Tag>Out {tokens(channel.attribution.output_tokens)}</Tag>
    </Line>
  </Card>
{/snippet}

{#snippet outcomes()}
  <Rule label="Delivery State Machine & Attribution" />
  <Grid columns={2} gap="0.55rem">
    {@render deliverycard()}
    {@render attributioncard()}
  </Grid>
{/snippet}

<Card {mark}>
  <Stack gap="0.55rem">
    {@render top()}
    {#if channel.last_error}
      <Note tone="danger">{channel.last_error}</Note>
    {/if}
    {@render funnelblock()}
    {@render circuitblock()}
    {@render outcomes()}
  </Stack>
</Card>
