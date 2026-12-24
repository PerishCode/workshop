<script lang="ts">
import { Chart, Dashgrid, Panel } from "@workshop/chart";
import type { Dashboard, Quotasnapshot, Dashboardwindow } from "@workshop/client";
import { Empty, Grid, Line, Meter, Segment, Stack, Tag, Text } from "@workshop/components";
import { displaylabel, duration, percent, tokens } from "../lib/format";
import Trackmix from "../views/group/Trackmix.svelte";
import Fleetstrip from "./sub/Fleetstrip.svelte";
import Breakdown from "./sub/Breakdown.svelte";
import { rolemeter, rolename, roletone, sortroles } from "../views/group/sub/metrics";
import { costmodes, costusage, formatcost, harnesscost, quotalegend, quotaratio, type Costmode } from "./quota";
import {
  efficiencyoption,
  groupoption,
  harnessrows,
  hasusage,
  reliabilityoption,
  reliabilitytone,
  spendoption,
  streakchart,
  streaktone,
  tokenoption,
  topstreaks,
  billingmodes,
  type Billingmode,
} from "../views/group/charts";
import { quotavelocity } from "./quota";
import { trailingcaption } from "../window/kpi";
import {
  billable,
  cachepct,
  metricmodes,
  metricvalue,
  originrows,
  quotaunits,
  effectiveweight,
  exactquota,
  relaypct,
  rolesplit,
  share,
  usagebreakdown,
  type Metricmode,
} from "./telemetry";

let {
  dashboard,
  window,
  quotaSnapshot,
  quotaHistory,
  scope = "",
  mode = $bindable<Costmode>("tokens"),
  opengroup,
  openagent,
}: {
  dashboard: Dashboard;
  window?: Dashboardwindow;
  quotaSnapshot?: Quotasnapshot;
  quotaHistory?: Quotasnapshot[];
  scope?: string;
  mode?: Costmode;
  opengroup?: (id: string) => void;
  openagent?: (groupid: string, agentid: string) => void;
} = $props();

let billing = $state<Billingmode>("billable");
let metric = $state<Metricmode>("billable");

let active = $derived(hasusage(dashboard));
let quota = $derived(mode === "quota");
let ratio = $derived(quota ? quotaratio(dashboard) : 1);
let total = $derived(costusage(dashboard, mode));
let tokentag = $derived(formatcost(total.total, mode) + " · " + percent(dashboard.usage.cache_hit_rate) + " cache");
let pertask = $derived(
  quota ? dashboard.efficiency.tokens_per_settled_task * ratio : dashboard.efficiency.tokens_per_settled_task,
);
let spendtag = $derived(dashboard.usage.turns + " turns · " + formatcost(pertask, mode) + "/task");
let streaktag = $derived((dashboard.operations?.total_ops ?? 0) + " ops");
let qualitytag = $derived(percent(dashboard.quality.first_pass_rate) + " first-pass");
let efftag = $derived(
  "Avg " + duration(dashboard.efficiency.avg_turn_ms) + " · Cycle " + duration(dashboard.efficiency.avg_task_cycle_ms),
);
let grouptag = $derived(dashboard.usage.by_group.length + " groups");
let highlights = $derived(topstreaks(dashboard));
let hasops = $derived((dashboard.operations?.total_ops ?? 0) > 0);
let hasquality = $derived(dashboard.usage.by_harness.length > 0 || dashboard.quality.total_tasks > 0);
let hasgroups = $derived(dashboard.usage.by_group.length > 0);
let haseff = $derived(dashboard.usage.turns > 0 || dashboard.efficiency.total_active_ms > 0);
let hasmetrics = $derived(Boolean(dashboard.usage.turns || dashboard.fleet.total_groups));
let byrole = $derived(sortroles(usagebreakdown(dashboard.usage).roles));
let split = $derived(rolesplit(dashboard));
let splititems = $derived(
  split
    ? [
        { label: "Turns", values: split.turns },
        { label: "Billable Tokens", values: split.billable },
        { label: "Est. Quota Units", values: split.quota },
      ]
    : [],
);
let origins = $derived(originrows(dashboard));
let modelrows = $derived(dashboard.usage.by_model.length ? dashboard.usage.by_model : dashboard.usage.by_harness);
let modeltotal = $derived(modelrows.reduce((sum, row) => sum + metricvalue(row, metric), 0));
let modelbillable = $derived(modelrows.reduce((sum, row) => sum + billable(row), 0));
let modelquota = $derived(modelrows.reduce((sum, row) => sum + quotaunits(row), 0));
let origintotal = $derived(origins.reduce((sum, row) => sum + billable(row), 0));
type Harnessrow = ReturnType<typeof harnessrows>[number];
let costfmt = (value: number) => formatcost(value, mode);
let maxrole = $derived(Math.max(1, ...byrole.map((row) => (quota ? quotaunits(row) : row.usage.total))));
let roletag = $derived(byrole.length + " roles");
let velocity = $derived(quotavelocity(quotaSnapshot, quotaHistory));
let velocitylabel = $derived(
  velocity?.burn
    ? `${velocity.burn.toFixed(1)} pp/h · ${velocity.runway?.toFixed(1) ?? "—"}h runway`
    : "Velocity unavailable",
);
let remaininglabel = $derived(velocity ? `${velocity.remaining.toFixed(0)}% remaining` : "Quota unavailable");
let prefixlabel = $derived(`Prefix alerts 24h ${dashboard.operations?.repeated_prefix_alerts_24h ?? 0}`);
let firinglabel = $derived(`Firing ${dashboard.operations?.firing_prefix_alerts ?? 0}`);
let billablelabel = $derived(
  `Billable ${percent(share(dashboard.usage.billable_tokens ?? dashboard.usage.total.input - dashboard.usage.total.cached + dashboard.usage.total.output, dashboard.usage.total.total) / 100)}`,
);
</script>

{#snippet streakhighlights()}
  <Line flow="fold" gap="0.3rem">
    {#each highlights as row, index (row.turn_id + "-" + index)}
      <Tag tone={streaktone(row.ops)}>
        {row.agent_name} · {row.category} {row.ops} ops ({row.serial_waves}w · {duration(row.duration_ms)})
      </Tag>
    {:else}
      <Text kind="muted">No multi-op streaks recorded yet.</Text>
    {/each}
  </Line>
{/snippet}

{#snippet qualitymeta()}
  <Line flow="fold" gap="0.3rem">
    <Tag tone="ok">{dashboard.quality.settled_tasks}/{dashboard.quality.total_tasks} settled</Tag>
    <Tag tone="accent">{dashboard.quality.open_tasks} open</Tag>
    <Tag tone={dashboard.quality.failed_turns ? "danger" : "neutral"}>{dashboard.quality.failed_turns} failed</Tag>
    <Tag tone={dashboard.quality.limited_turns ? "warn" : "neutral"}>{dashboard.quality.limited_turns} limited</Tag>
    <Tag>{dashboard.quality.cancelled_turns} cancelled</Tag>
    <Tag tone={(dashboard.quality.unknown_turns ?? 0) ? "warn" : "neutral"}>
      {dashboard.quality.unknown_turns ?? 0} unknown
    </Tag>
    <Tag tone={(dashboard.quality.wasted_tokens ?? 0) ? "warn" : "neutral"}>
      Wasted {tokens(dashboard.quality.wasted_tokens ?? 0)}
    </Tag>
    <Tag tone="accent">Harness {percent(dashboard.quality.first_pass_rate)} completion</Tag>
    <Tag tone="ok"
      >Terminal {percent(dashboard.quality.terminal_settlement_rate ?? dashboard.quality.first_pass_rate)}</Tag
    >
    <Tag tone="warn"
      >Review backlog {(dashboard.quality.awaiting_review_tasks ?? 0) + (dashboard.quality.verified_tasks ?? 0)}</Tag
    >
  </Line>
{/snippet}

{#snippet efficiencymeta()}
  <Line flow="fold" gap="0.3rem">
    <Tag>Active {duration(dashboard.efficiency.total_active_ms)}</Tag>
    <Tag tone="accent">{tokens(dashboard.efficiency.tokens_per_settled_task)} / settled</Tag>
    <Tag>Coord Tax {percent(dashboard.efficiency.coordination_quota_share ?? 0)}</Tag>
    <Tag>Exec / Completed {tokens(dashboard.efficiency.exec_tokens_per_completed_task ?? 0)}</Tag>
    <Tag>Cache {percent(dashboard.usage.cache_hit_rate)}</Tag>
    <Tag>{dashboard.quality.total_repairs} repairs</Tag>
  </Line>
{/snippet}

{#snippet streakpanel()}
  <Panel
    span={7}
    title="Operation Streaks Distribution"
    subtitle="Base vs 3+ serial streak operation counts by category"
    badge={streaktag}
    tone={(dashboard.operations?.ge4_ops_ratio ?? 0) >= 0.4 ? "warn" : "neutral"}
  >
    <Stack gap="0.45rem">
      <Chart
        option={streakchart(dashboard)}
        height="13.5rem"
        empty={!hasops}
        emptytext="No operation streaks recorded yet"
      />
      {@render streakhighlights()}
      <Line flow="fold" gap="0.3rem">
        <Tag tone={(dashboard.operations?.repeated_prefix_alerts_24h ?? 0) > 0 ? "warn" : "neutral"}>{prefixlabel}</Tag>
        <Tag tone={(dashboard.operations?.firing_prefix_alerts ?? 0) > 0 ? "danger" : "neutral"}>{firinglabel}</Tag>
      </Line>
    </Stack>
  </Panel>
{/snippet}

{#snippet qualitypanel()}
  <Panel
    span={5}
    title="Reliability & Harness Success"
    subtitle="Terminal outcomes and delivery settlement"
    badge={qualitytag}
    tone={reliabilitytone(dashboard)}
  >
    <Stack gap="0.45rem">
      <Chart
        option={dashboard.usage.by_harness.length ? reliabilityoption(dashboard) : efficiencyoption(dashboard)}
        height="13.5rem"
        empty={!hasquality}
        emptytext="No harness runs or settled tasks yet"
      />
      {@render qualitymeta()}
    </Stack>
  </Panel>
{/snippet}

{#snippet grouppanel()}
  <Panel
    span={6}
    title="Usage by Group"
    subtitle={quota ? "Exact per-turn weighted quota units" : "Token consumption across active workspaces"}
    badge={grouptag}
  >
    <Chart
      option={groupoption(dashboard, mode)}
      height="13.5rem"
      empty={!hasgroups}
      emptytext="No group token usage recorded yet"
    />
  </Panel>
{/snippet}

{#snippet efficiencypanel()}
  <Panel
    span={scope === "" ? 6 : 12}
    title="Efficiency & Cost Governance"
    subtitle="Active time, task cycle, concurrency and cache"
    badge={efftag}
    tone="ok"
  >
    <Stack gap="0.45rem">
      <Chart
        option={efficiencyoption(dashboard)}
        height="13.5rem"
        empty={!haseff}
        emptytext="No efficiency telemetry yet"
      />
      {@render efficiencymeta()}
    </Stack>
  </Panel>
{/snippet}

{#snippet tokenpanel()}
  <Panel
    span={4}
    title="Token Usage Mix"
    subtitle={quota
      ? "Billable (Uncached + Output) · Cache Hit % · Exact total QU"
      : "Deduplicated input, cached and output tokens"}
    badge={tokentag}
    tone="accent"
  >
    <Chart
      option={tokenoption(dashboard, mode)}
      height="14rem"
      empty={!active}
      emptytext="No token usage recorded yet"
    />
    <Line flow="fold" gap="0.3rem">
      <Tag>{billablelabel}</Tag>
      <Tag>Cache Hit {percent(dashboard.usage.cache_hit_rate)}</Tag>
      {#if quota}
        <Tag tone="accent">Exact QU {tokens(exactquota(dashboard.usage))}u</Tag>
      {/if}
    </Line>
  </Panel>
{/snippet}

{#snippet costtoggle()}
  <Segment label="Cost view" options={costmodes} bind:value={mode} />
{/snippet}

{#snippet billingtoggle()}
  <Line flow="fold" gap="0.35rem">
    <Segment label="Billing" options={billingmodes} bind:value={billing} />
    {@render costtoggle()}
  </Line>
{/snippet}

{#snippet spendtagitem(row: Harnessrow)}
  {@const cost = harnesscost(dashboard, row, mode)}
  <Tag tone={row.key === "pi" || row.key === "lathe" ? "ok" : row.key === "codex" ? "accent" : "neutral"}>
    {displaylabel(row.label)}{cost.weight ? " (" + cost.weight + ")" : ""} · {row.turns} turns ·
    {formatcost(cost.total, mode)}
  </Tag>
{/snippet}

{#snippet spendmeta()}
  <Stack gap="0.3rem">
    <Line flow="fold" gap="0.3rem">
      {#each harnessrows(dashboard) as row, index (row.key + "-" + index)}
        {@render spendtagitem(row)}
      {/each}
    </Line>
    {#if quota}
      <Text kind="muted">Formula: tokens × weight · {quotalegend}</Text>
    {/if}
  </Stack>
{/snippet}

{#snippet spendpanel()}
  <Panel
    span={8}
    title="Usage by Harness & Model"
    subtitle={quota ? "Exact quota units · " + quotalegend : "Spend and turns across models and harnesses"}
    badge={spendtag}
    tone="ok"
    actions={billingtoggle}
  >
    <Stack gap="0.45rem">
      <Segment label="Model metric" options={[...metricmodes]} bind:value={metric} />
      <Line flow="fold" gap="0.35rem">
        <Tag tone={velocity?.burn ? "warn" : "neutral"}>{velocitylabel}</Tag>
        <Tag tone={velocity && velocity.remaining < 25 ? "danger" : "accent"}>{remaininglabel}</Tag>
      </Line>
      <Chart
        option={spendoption(dashboard, "tokens", billing, metric)}
        height="14rem"
        empty={!dashboard.usage.by_model.length && !dashboard.usage.by_harness.length}
        emptytext="No harness or model turns recorded yet"
      />
      {#if trailingcaption(window)}
        <Text kind="muted">{trailingcaption(window)}</Text>
      {/if}
      {#if dashboard.usage.by_harness.length}
        {@render spendmeta()}
      {:else if quota}
        <Text kind="muted">Formula: tokens × weight · {quotalegend}</Text>
      {/if}
      {#if modelrows.length}
        {@render modelitems()}
      {/if}
    </Stack>
  </Panel>
{/snippet}

{#snippet modelitems()}
  <Stack gap="0.25rem">
    {#each modelrows as row, index (row.key + "-" + index)}
      {@render modelitem(row)}
    {/each}
  </Stack>
{/snippet}

{#snippet modelitem(row: (typeof modelrows)[number])}
  {@const value = metricvalue(row, metric)}
  {@const coord = row.coord_turns ?? 0}
  {@const exec = row.exec_turns ?? 0}
  <Line flow="fold" justify="space-between" gap="0.3rem">
    <Text>{displaylabel(row.label)}</Text>
    <Line flow="fold" gap="0.25rem">
      <Tag>{percent(share(value, modeltotal) / 100)}</Tag>
      <Tag>Raw {tokens(row.usage.total)}</Tag>
      <Tag>Cache {percent(cachepct(row) / 100)}</Tag>
      <Tag>Billable {percent(share(billable(row), modelbillable) / 100)}</Tag>
      <Tag>Quota {percent(share(quotaunits(row), modelquota) / 100)}</Tag>
      {#if coord + exec > 0}
        <Tag>C {percent(share(coord, coord + exec) / 100)} / E {percent(share(exec, coord + exec) / 100)}</Tag>
      {/if}
    </Line>
  </Line>
{/snippet}

{#snippet roleitem(row: (typeof byrole)[number])}
  {@const value = quota ? quotaunits(row) : row.usage.total}
  {@const totalturns = dashboard.usage.turns}
  {@const totalphysical = dashboard.usage.total.input - dashboard.usage.total.cached + dashboard.usage.total.output}
  {@const totalquota = byrole.reduce((sum, item) => sum + quotaunits(item), 0)}
  <Stack gap="0.2rem">
    <Line flow="fold" justify="space-between" gap="0.35rem">
      <Tag tone={roletone(row.key)}>{rolename(row)}</Tag>
      <Text kind="muted">{row.turns} turns</Text>
    </Line>
    <Meter
      label={rolename(row) + " · " + duration(row.duration_ms)}
      {value}
      max={maxrole}
      format={costfmt}
      tone={rolemeter(row.key)}
    />
    <Line flow="fold" gap="0.25rem">
      <Tag>Turns {percent(share(row.turns, totalturns) / 100)}</Tag>
      <Tag>Physical {percent(share(billable(row), totalphysical) / 100)}</Tag>
      <Tag>Exact QU {percent(share(quotaunits(row), totalquota) / 100)}</Tag>
      <Tag>Cache {percent(cachepct(row) / 100)}</Tag>
      {#if quota}
        <Tag tone="accent">{effectiveweight(row).toFixed(1)}x</Tag>
      {/if}
    </Line>
  </Stack>
{/snippet}

{#snippet rolepanel()}
  <Panel
    span={12}
    title="Usage by Role"
    subtitle={quota ? "Exact weighted quota units by role" : "Chief, Deputy, Leader and Worker attribution"}
    badge={roletag}
  >
    <Grid columns={Math.min(4, Math.max(1, byrole.length))}>
      {#each byrole as row, index (row.key + "-" + index)}
        {@render roleitem(row)}
      {/each}
    </Grid>
  </Panel>
{/snippet}

<Fleetstrip {dashboard} {window} />
{#if hasmetrics}
  <Stack gap="0.9rem">
    <Dashgrid>
      {@render tokenpanel()}
      {@render spendpanel()}
      {@render streakpanel()}
      {@render qualitypanel()}
      {#if scope === ""}
        {@render grouppanel()}
      {/if}
      {@render efficiencypanel()}
      {#if byrole.length > 0}
        {@render rolepanel()}
      {/if}
      <Breakdown {dashboard} />
    </Dashgrid>
    <Trackmix {dashboard} {opengroup} {openagent} />
  </Stack>
{:else}
  <Empty icon="sliders" title="No metrics yet" hint="Create a group and spawn an agent to record live telemetry." />
{/if}
