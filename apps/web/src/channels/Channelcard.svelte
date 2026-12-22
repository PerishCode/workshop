<script lang="ts">
import type { Channelmetric, Channelrule, Circuitmode } from "@workshop/client";
import { Button, Card, Grid, Icon, Line, Meter, Note, Rule, Segment, Stack, Tag, Text } from "@workshop/components";
import { percent, tokens } from "../lib/format";
import {
  circuitlabel,
  circuitoptions,
  circuittone,
  healthlabel,
  healthmark,
  kindicon,
  offloadratio,
  ruleaction,
  rulematch,
  shieldedcount,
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
let shielded = $derived(shieldedcount(channel.funnel));
let ratio = $derived(offloadratio(channel.funnel));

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
  <Rule label="Ingress Funnel" />
  <Meter
    label={`0-Token Shielded (${percent(ratio)})`}
    value={shielded}
    max={Math.max(1, channel.funnel.ingress_total)}
    tone={ratio >= 0.5 ? "ok" : "accent"}
  />
  <Line flow="fold" gap="0.3rem">
    <Tag>Total {channel.funnel.ingress_total}</Tag>
    <Tag tone="ok">0-Token Static {channel.funnel.handled_zero_token}</Tag>
    <Tag tone="ok">Alert Folded {channel.funnel.alert_folded}</Tag>
    <Tag tone={channel.funnel.breaker_blocked ? "warn" : "neutral"}>
      Breaker Blocked {channel.funnel.breaker_blocked}
    </Tag>
    <Tag tone={channel.funnel.quota_shed ? "warn" : "neutral"}>Quota Shed {channel.funnel.quota_shed}</Tag>
    <Tag tone={channel.funnel.quarantined ? "danger" : "neutral"}>Quarantined {channel.funnel.quarantined}</Tag>
    <Tag tone="accent">Woke Turns {channel.funnel.woke_turns}</Tag>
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
  <Card compact mark={channel.deliveries.unknown || channel.deliveries.failed ? "danger" : "ok"}>
    <Text kind="label">Delivery Outcomes</Text>
    <Line flow="fold" gap="0.3rem">
      <Tag tone="ok">{channel.deliveries.applied} applied</Tag>
      <Tag tone={channel.deliveries.pending ? "accent" : "neutral"}>{channel.deliveries.pending} pending</Tag>
      <Tag tone={channel.deliveries.failed ? "danger" : "neutral"}>{channel.deliveries.failed} failed</Tag>
      <Tag tone={channel.deliveries.unknown ? "danger" : "neutral"} dot={channel.deliveries.unknown > 0}>
        {channel.deliveries.unknown} unknown
      </Tag>
    </Line>
    {#if channel.deliveries.unknown > 0}
      <Note tone="warn">Unknown delivery outcomes cannot be blindly retried — inspect before resending.</Note>
    {/if}
  </Card>
{/snippet}

{#snippet attributioncard()}
  <Card compact mark="accent">
    <Text kind="label">Token Attribution</Text>
    <Text kind="metric">{tokens(channel.attribution.total_tokens)}</Text>
    <Line flow="fold" gap="0.3rem">
      <Tag tone="accent">{channel.attribution.turns} turns</Tag>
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
