<script lang="ts">
import type {
  Dashboard,
  Dispatch,
  Groupinspection,
  Leaderstreakalert,
  Slowhumanturn,
  Snapshot,
} from "@workshop/client";
import { Button, Card, Grid, Line, Rule, Stack, Tag, Text } from "@workshop/components";
import { duration } from "../lib/format";
import type { Store } from "../lib/store";
import Governance from "../views/group/Governance.svelte";
import Streaks from "../views/group/Streaks.svelte";
import Dashops from "../window/Dashops.svelte";

let {
  store,
  data,
  dashboard,
  scope = "",
  openagent,
  opengroup,
  initialdispatches,
  initialinspections,
  inspectionsunavailable,
}: {
  store?: Store;
  data: Snapshot;
  dashboard: Dashboard;
  scope?: string;
  openagent?: (groupid: string, agentid: string) => void;
  opengroup?: (id: string) => void;
  initialdispatches?: Dispatch[];
  initialinspections?: Groupinspection[];
  inspectionsunavailable?: boolean;
} = $props();

let latency = $derived(dashboard.human_turn_latency);
let leaderstreaks = $derived(dashboard.leader_tool_streak_alerts);
</script>

{#snippet slowrow(row: Slowhumanturn)}
  <Line flow="fold" justify="space-between" gap="0.35rem">
    <Line flow="fold" gap="0.3rem">
      <Tag tone="warn">{duration(row.duration_ms)}</Tag>
      <Text kind="heading" as="span">{row.agent_name}</Text>
      <Text kind="mono">{row.tool_calls} tools</Text>
    </Line>
    {#if openagent}
      <Button size="sm" kind="ghost" label="Inspect" onclick={() => openagent(row.group_id, row.agent_id)} />
    {/if}
  </Line>
{/snippet}

{#snippet leaderrow(row: Leaderstreakalert)}
  <Line flow="fold" justify="space-between" gap="0.35rem">
    <Line flow="fold" gap="0.3rem">
      <Tag tone="warn">{row.tool_calls} tools</Tag>
      <Tag>{row.read_calls} reads</Tag>
      <Text kind="mono">{duration(row.duration_ms)}</Text>
    </Line>
    {#if openagent}
      <Button size="sm" kind="ghost" label="Inspect" onclick={() => openagent(row.group_id, row.agent_id)} />
    {/if}
  </Line>
{/snippet}

{#snippet latencycard()}
  {#if latency}
    <Card compact mark={latency.slow_count > 0 ? "warn" : "ok"}>
      <Line flow="fold" justify="space-between" gap="0.4rem">
        <Text kind="heading">Human Turn Latency</Text>
        <Tag tone={latency.slow_count > 0 ? "warn" : "ok"}>{latency.slow_count} slow</Tag>
      </Line>
      <Line flow="fold" gap="0.3rem">
        <Tag>{latency.sample_count} samples</Tag>
        <Tag>P50 {duration(latency.p50_ms)}</Tag>
        <Tag tone={latency.p90_ms > latency.threshold_ms ? "warn" : "neutral"}>P90 {duration(latency.p90_ms)}</Tag>
        <Tag>Max {duration(latency.max_ms)}</Tag>
      </Line>
      {#each latency.slow_turns.slice(0, 5) as row (row.turn_id)}
        {@render slowrow(row)}
      {/each}
    </Card>
  {/if}
{/snippet}

{#snippet streakalertcard(alerts: NonNullable<Dashboard["leader_tool_streak_alerts"]>)}
  <Card compact mark={alerts.over_budget_turns > 0 ? "warn" : "ok"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Leader Tool Streak Alerts</Text>
      <Tag tone={alerts.over_budget_turns > 0 ? "warn" : "ok"}>{alerts.over_budget_turns} over-budget</Tag>
    </Line>
    <Line flow="fold" gap="0.3rem">
      <Tag>Budget {alerts.tool_budget} tools</Tag>
      <Tag tone={alerts.read_heavy_turns > 0 ? "warn" : "neutral"}>{alerts.read_heavy_turns} read-heavy</Tag>
    </Line>
    {#each alerts.recent.slice(0, 5) as row (row.turn_id)}
      {@render leaderrow(row)}
    {/each}
  </Card>
{/snippet}

{#snippet signalsgrid()}
  <Grid columns={latency && leaderstreaks ? 2 : 1}>
    {@render latencycard()}
    {#if leaderstreaks}
      {@render streakalertcard(leaderstreaks)}
    {/if}
  </Grid>
{/snippet}

<Stack gap="0.9rem">
  <Dashops
    {store}
    {data}
    {scope}
    {openagent}
    {opengroup}
    {initialdispatches}
    {initialinspections}
    {inspectionsunavailable}
  />
  <Rule label="Runtime Diagnostics" />
  {#if latency || leaderstreaks}
    {@render signalsgrid()}
  {/if}
  <Governance {dashboard} />
  <Streaks operations={dashboard.operations} />
</Stack>
