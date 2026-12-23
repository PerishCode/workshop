<script lang="ts">
import { Chart, Dashgrid, Panel } from "@workshop/chart";
import type { Dashboard, Quotasnapshot, Dashboardwindow } from "@workshop/client";
import { Empty, Grid, Line, Meter, Segment, Stack, Tag, Text } from "@workshop/components";
import { duration, percent, tokens } from "../lib/format";
import Trackmix from "../views/group/Trackmix.svelte";
import { rolemeter, rolename, roletone, sortroles } from "../views/group/sub/metrics";
import {
  costmodes,
  costusage,
  formatcost,
  harnesscost,
  quotalegend,
  quotaratio,
  quotavalue,
  type Costmode,
} from "./quota";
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

let active = $derived(hasusage(dashboard));
let quota = $derived(mode === "quota");
let ratio = $derived(quota ? quotaratio(dashboard) : 1);
let total = $derived(costusage(dashboard, mode));
let tokentag = $derived(formatcost(total.total, mode) + " · " + percent(dashboard.usage.cache_hit_rate) + " cache");
let pertask = $derived(
  quota
    ? quotavalue(dashboard.efficiency.tokens_per_settled_task, ratio)
    : dashboard.efficiency.tokens_per_settled_task,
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
let byrole = $derived(sortroles(dashboard.usage.by_role ?? []));
type Harnessrow = ReturnType<typeof harnessrows>[number];
let rolecost = (value: number) => (quota ? quotavalue(value, ratio) : value);
let costfmt = (value: number) => formatcost(value, mode);
let maxrole = $derived(Math.max(1, ...byrole.map((row) => rolecost(row.usage.total))));
let roletag = $derived(byrole.length + " roles");
let mixnote = $derived("~" + ratio.toFixed(1) + "x fleet mix");
let velocity = $derived(quotavelocity(quotaSnapshot, quotaHistory));
let velocitylabel = $derived(
  velocity?.burn
    ? `${velocity.burn.toFixed(1)} pp/h · ${velocity.runway?.toFixed(1) ?? "—"}h runway`
    : "Velocity unavailable",
);
let remaininglabel = $derived(velocity ? `${velocity.remaining.toFixed(0)}% remaining` : "Quota unavailable");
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
  </Line>
{/snippet}

{#snippet efficiencymeta()}
  <Line flow="fold" gap="0.3rem">
    <Tag>Active {duration(dashboard.efficiency.total_active_ms)}</Tag>
    <Tag tone="accent">{tokens(dashboard.efficiency.tokens_per_settled_task)} / settled</Tag>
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
    subtitle={quota
      ? "Est. quota units across workspaces (" + mixnote + ")"
      : "Token consumption across active workspaces"}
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
    subtitle={quota ? "Weighted mix · " + quotalegend : "Deduplicated input, cached and output tokens"}
    badge={tokentag}
    tone="accent"
  >
    <Chart
      option={tokenoption(dashboard, mode)}
      height="14rem"
      empty={!active}
      emptytext="No token usage recorded yet"
    />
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
  <Tag tone={row.key === "pi" ? "ok" : row.key === "codex" ? "accent" : "neutral"}>
    {row.label}{cost.weight ? " (" + cost.weight + ")" : ""} · {row.turns} turns · {formatcost(cost.total, mode)}
  </Tag>
{/snippet}

{#snippet spendmeta()}
  <Stack gap="0.3rem">
    <Line flow="fold" gap="0.3rem">
      {#each harnessrows(dashboard) as row (row.key)}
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
    subtitle={quota ? "Est. quota units · " + quotalegend : "Spend and turns across models and harnesses"}
    badge={spendtag}
    tone="ok"
    actions={billingtoggle}
  >
    <Stack gap="0.45rem">
      <Line flow="fold" gap="0.35rem">
        <Tag tone={velocity?.burn ? "warn" : "neutral"}>{velocitylabel}</Tag>
        <Tag tone={velocity && velocity.remaining < 25 ? "danger" : "accent"}>{remaininglabel}</Tag>
      </Line>
      <Chart
        option={spendoption(dashboard, mode, billing)}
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
    </Stack>
  </Panel>
{/snippet}

{#snippet roleitem(row: (typeof byrole)[number])}
  <Stack gap="0.2rem">
    <Line flow="fold" justify="space-between" gap="0.35rem">
      <Tag tone={roletone(row.key)}>{rolename(row)}</Tag>
      <Text kind="muted">{row.turns} turns</Text>
    </Line>
    <Meter
      label={rolename(row) + " · " + duration(row.duration_ms)}
      value={rolecost(row.usage.total)}
      max={maxrole}
      format={costfmt}
      tone={rolemeter(row.key)}
    />
  </Stack>
{/snippet}

{#snippet rolepanel()}
  <Panel
    span={12}
    title="Usage by Role"
    subtitle={quota ? "Est. quota units by role (" + mixnote + ")" : "Chief, Deputy, Leader and Worker attribution"}
    badge={roletag}
  >
    <Grid columns={Math.min(4, Math.max(1, byrole.length))}>
      {#each byrole as row (row.key)}
        {@render roleitem(row)}
      {/each}
    </Grid>
  </Panel>
{/snippet}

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
    </Dashgrid>
    <Trackmix {dashboard} {opengroup} {openagent} />
  </Stack>
{:else}
  <Empty icon="sliders" title="No metrics yet" hint="Create a group and spawn an agent to record live telemetry." />
{/if}
