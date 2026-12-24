<script lang="ts">
import { Button, Card, Grid, Line, Meter, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Bucket, Dashboard, Stalledturn } from "@workshop/client";
import { displaylabel, duration, percent, tokens } from "../../lib/format";
import { rolemeter, rolename, roletone, sortroles } from "./sub/metrics";

let {
  dashboard,
  openagent,
}: {
  dashboard: Dashboard;
  openagent?: (agentid: string) => void;
} = $props();

let timeouts = $derived(dashboard.fleet.inbox_timeouts ?? 0);
let stalled = $derived(dashboard.fleet.stalled_turns ?? []);
let hasfriction = $derived(timeouts > 0 || stalled.length > 0);
let eff = $derived(dashboard.efficiency);
let qual = $derived(dashboard.quality);
let usage = $derived(dashboard.usage);
let singlethread = $derived(eff.single_thread_ratio ?? 0);
let leaderedits = $derived(eff.leader_direct_edits ?? 0);
let totaledits = $derived(eff.total_edits ?? 0);
let leaderratio = $derived(eff.leader_edit_ratio ?? 0);
let wastedms = $derived(qual.wasted_ms ?? 0);
let wastedratio = $derived(qual.wasted_time_ratio ?? 0);
let wastedtokens = $derived(qual.wasted_tokens ?? 0);
let byrole = $derived(sortroles(usage.by_role ?? []));
let bytier = $derived(usage.by_tier ?? []);
let maxrole = $derived(Math.max(1, ...byrole.map((row) => row.usage.total)));
let maxtier = $derived(Math.max(1, ...bytier.map((row) => row.usage.total)));

function tierlabel(row: Bucket) {
  return row.label + " · " + row.turns + " turns · " + duration(row.duration_ms);
}

function harnesslabel(row: Bucket) {
  const done = row.completed_turns ?? 0;
  const ended = row.ended_turns ?? row.turns;
  return displaylabel(row.label) + " · " + done + "/" + ended + " completed (" + percent(row.success_rate ?? 0) + ")";
}
</script>

{#snippet stalledrow(row: Stalledturn)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.35rem">
      <Tag tone="danger" dot>stalled</Tag>
      <Tag>{row.role}</Tag>
      <Text kind="heading" as="span">{row.agent_name}</Text>
      <Text kind="mono">{duration(row.elapsed_ms)} · {row.tool_count} tools</Text>
    </Line>
    {#if openagent}
      <Button size="sm" kind="ghost" label="Inspect" onclick={() => openagent(row.agent_id)} />
    {/if}
  </Line>
{/snippet}

{#snippet frictioncard()}
  <Card compact mark={stalled.length ? "danger" : "warn"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Friction Alerts</Text>
      {#if timeouts > 0}
        <Tag tone="warn">{timeouts} inbox timeouts</Tag>
      {/if}
    </Line>
    {#each stalled as row (row.turn_id)}
      {@render stalledrow(row)}
    {/each}
  </Card>
{/snippet}

{#snippet parallelismcard()}
  <Card mark={singlethread > 0.5 ? "warn" : "ok"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Parallelism &amp; Cycle Split</Text>
      <Tag tone="accent">{(eff.effective_concurrency ?? 0).toFixed(2)}x concurrency</Tag>
    </Line>
    <Line flow="fold" gap="0.35rem">
      <Tag>Busy {duration(eff.wall_clock_busy_ms ?? 0)}</Tag>
      <Tag tone={singlethread > 0.5 ? "warn" : "ok"}>Single-thread {percent(singlethread)}</Tag>
      <Tag>Exec {duration(eff.avg_exec_ms ?? 0)}</Tag>
      <Tag>Settle lag {duration(eff.avg_settle_lag_ms ?? 0)}</Tag>
      <Tag>P90 cycle {duration(eff.p90_task_cycle_ms ?? 0)}</Tag>
    </Line>
    <Meter
      label={"Single-thread share · " + percent(singlethread)}
      value={Math.round(singlethread * 100)}
      max={100}
      tone={singlethread > 0.5 ? "warn" : "ok"}
    />
  </Card>
{/snippet}

{#snippet roleitem(row: Bucket)}
  <Stack gap="0.2rem">
    <Line flow="fold" justify="space-between" gap="0.35rem">
      <Tag tone={roletone(row.key)}>{rolename(row)}</Tag>
      {#if row.settled_tasks !== undefined}
        <Text kind="muted">{row.settled_tasks} settled</Text>
      {/if}
    </Line>
    <Meter
      label={row.turns + " turns · " + duration(row.duration_ms)}
      value={row.usage.total}
      max={maxrole}
      format={tokens}
      tone={rolemeter(row.key)}
    />
  </Stack>
{/snippet}

{#snippet delegationcard()}
  <Card mark={leaderratio >= 0.3 && leaderedits > 0 ? "warn" : "accent"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Delegation &amp; Context Pressure</Text>
      <Tag tone="accent">{tokens(usage.avg_tokens_per_step ?? 0)} tok/step</Tag>
    </Line>
    <Line flow="fold" gap="0.35rem">
      <Tag tone="ok">{percent(usage.cache_hit_rate)} cache</Tag>
      <Tag tone={leaderratio >= 0.3 && leaderedits > 0 ? "warn" : "neutral"}>
        Leader edits {leaderedits}/{totaledits} ({percent(leaderratio)})
      </Tag>
    </Line>
    <Rule label="By Role" />
    {#each byrole as row (row.key)}
      {@render roleitem(row)}
    {:else}
      <Text kind="muted">No role attribution yet</Text>
    {/each}
    <Rule label="By Tier" />
    {#each bytier as row (row.key)}
      <Meter label={tierlabel(row)} value={row.usage.total} max={maxtier} format={tokens} />
    {:else}
      <Text kind="muted">No tier attribution yet</Text>
    {/each}
  </Card>
{/snippet}

{#snippet reliabilitycard()}
  <Card mark={(qual.unknown_turns ?? 0) > 0 || qual.failed_turns > 0 ? "danger" : "ok"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Reliability &amp; Waste</Text>
      <Tag tone={wastedratio >= 0.15 ? "danger" : wastedms > 0 ? "warn" : "neutral"}>
        Wasted {duration(wastedms)} · {tokens(wastedtokens)} tok
      </Tag>
    </Line>
    <Line flow="fold" gap="0.35rem">
      <Tag tone="ok">{qual.completed_turns ?? 0} completed</Tag>
      <Tag tone={(qual.unknown_turns ?? 0) > 0 ? "danger" : "neutral"}>{qual.unknown_turns ?? 0} unknown</Tag>
      <Tag tone={qual.failed_turns ? "danger" : "neutral"}>{qual.failed_turns} failed</Tag>
      <Tag tone={qual.limited_turns ? "warn" : "neutral"}>{qual.limited_turns} limited</Tag>
      <Tag>{qual.cancelled_turns} cancelled</Tag>
    </Line>
    <Meter
      label={"Wasted time ratio · " + percent(wastedratio)}
      value={Math.round(wastedratio * 100)}
      max={100}
      tone={wastedratio >= 0.15 ? "danger" : wastedms > 0 ? "warn" : "ok"}
    />
    <Rule label="Harness Reliability" />
    {#each usage.by_harness as row (row.key)}
      <Meter
        label={harnesslabel(row)}
        value={Math.round((row.success_rate ?? 0) * 100)}
        max={100}
        tone={(row.success_rate ?? 0) < 0.7 && (row.ended_turns ?? row.turns) > 0 ? "danger" : "ok"}
      />
    {:else}
      <Text kind="muted">No harness runs recorded yet</Text>
    {/each}
  </Card>
{/snippet}

<Stack gap="0.75rem">
  {#if hasfriction}
    {@render frictioncard()}
  {/if}
  {@render parallelismcard()}
  <Grid columns={2}>
    {@render delegationcard()}
    {@render reliabilitycard()}
  </Grid>
</Stack>
