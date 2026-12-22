<script lang="ts">
import type { Dashboard, Dashboardwindow, Dashtab, Snapshot } from "@workshop/client";
import { Button, Card, Grid, Line, Stack, Tag, Text } from "@workshop/components";
import Channelpanel from "../channels/Channelpanel.svelte";
import { duration } from "../lib/format";
import type { Store } from "../lib/store";
import Secretarydesk from "../views/group/sub/Secretarydesk.svelte";
import Usagekpi from "../window/Usagekpi.svelte";
import { windowlabel } from "../window/kpi";

let {
  store,
  data,
  dashboard,
  window = "24h",
  opengroup,
  openchannels,
  opentab,
}: {
  store?: Store;
  data: Snapshot;
  dashboard: Dashboard;
  window?: Dashboardwindow;
  opengroup?: (id: string) => void;
  openchannels?: () => void;
  opentab?: (next: Dashtab) => void;
} = $props();

let activeagents = $derived(dashboard.fleet.active_agents ?? dashboard.fleet.total_agents);
let liveleases = $derived(dashboard.fleet.live_leases ?? dashboard.fleet.streaming_agents);
let retiredagents = $derived(dashboard.fleet.retired_agents ?? 0);
let timeouts = $derived(dashboard.fleet.inbox_timeouts ?? 0);
let stalled = $derived(dashboard.fleet.stalled_turns?.length ?? 0);
let friction = $derived(timeouts + stalled);
let slowturns = $derived(dashboard.human_turn_latency?.slow_count ?? 0);
let overbudget = $derived(dashboard.leader_tool_streak_alerts?.over_budget_turns ?? 0);
let tieralerts = $derived(dashboard.tier_overprovisioning_alerts?.length ?? 0);
let hasanomalies = $derived(
  friction > 0 || dashboard.fleet.error_agents > 0 || slowturns > 0 || overbudget > 0 || tieralerts > 0,
);
</script>

{#snippet agentbadges()}
  <Line flow="fold" gap="0.35rem">
    <Tag tone={liveleases ? "ok" : "neutral"}>{liveleases} live</Tag>
    <Tag tone="neutral">{retiredagents} retired</Tag>
    {#if dashboard.fleet.error_agents}
      <Tag tone="danger">{dashboard.fleet.error_agents} error</Tag>
    {/if}
    {#if friction > 0}
      <Tag tone="warn">{friction} friction</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet fleet()}
  <Grid columns={4} gap="0.75rem">
    <Card compact mark={dashboard.fleet.active_groups ? "ok" : "neutral"}>
      <Text kind="label">Groups</Text>
      <Text kind="metric">{dashboard.fleet.active_groups} / {dashboard.fleet.total_groups}</Text>
      <Text kind="muted">Active / total groups</Text>
    </Card>
    <Card compact mark={friction ? "warn" : liveleases ? "ok" : "neutral"}>
      <Text kind="label">Runtime Agents</Text>
      <Text kind="metric">{activeagents}</Text>
      {@render agentbadges()}
    </Card>
    <Card compact mark={dashboard.quality.open_tasks ? "accent" : "ok"}>
      <Text kind="label">Tasks</Text>
      <Text kind="metric">{dashboard.quality.settled_tasks} / {dashboard.quality.total_tasks}</Text>
      <Text kind="muted">{dashboard.quality.open_tasks} open · {dashboard.quality.total_repairs} repairs</Text>
    </Card>
    <Card compact mark="accent">
      <Text kind="label">Turns Ledger</Text>
      <Text kind="metric">{dashboard.usage.turns}</Text>
      <Text kind="muted">Avg {duration(dashboard.efficiency.avg_turn_ms)} per turn</Text>
    </Card>
  </Grid>
{/snippet}

{#snippet anomalytags()}
  <Line flow="fold" gap="0.35rem">
    {#if dashboard.fleet.error_agents > 0}
      <Tag tone="danger">{dashboard.fleet.error_agents} error agents</Tag>
    {/if}
    {#if timeouts > 0}
      <Tag tone="warn">{timeouts} inbox timeouts</Tag>
    {/if}
    {#if stalled > 0}
      <Tag tone="warn">{stalled} stalled turns</Tag>
    {/if}
    {#if slowturns > 0}
      <Tag tone="warn">{slowturns} slow human turns</Tag>
    {/if}
    {#if overbudget > 0}
      <Tag tone="warn">{overbudget} leader streak alerts</Tag>
    {/if}
    {#if tieralerts > 0}
      <Tag tone="warn">{tieralerts} tier overprovisioning</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet anomalyactions()}
  {#if opentab}
    <Line flow="fold" gap="0.3rem">
      <Button size="sm" kind="ghost" label="Operations ↗" onclick={() => opentab("operations")} />
      <Button size="sm" kind="ghost" label="Telemetry ↗" onclick={() => opentab("telemetry")} />
    </Line>
  {/if}
{/snippet}

{#snippet anomalies()}
  {#if hasanomalies}
    <Card compact mark="warn">
      <Line flow="fold" justify="space-between" gap="0.5rem">
        <Text kind="heading" as="span">Friction &amp; Anomaly Callouts</Text>
        {@render anomalyactions()}
      </Line>
      {@render anomalytags()}
    </Card>
  {/if}
{/snippet}

<Stack gap="0.9rem">
  {@render fleet()}
  <Usagekpi usage={dashboard.usage} label={windowlabel(window)} />
  {@render anomalies()}
  <Channelpanel {store} {window} {openchannels} />
  <Secretarydesk {store} snap={data} navigate={opengroup} />
</Stack>
