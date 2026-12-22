<script lang="ts">
import { Button, Card, Grid, Line, Meter, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Canarycohort, Dashboard, Tieralert } from "@workshop/client";
import { duration, percent, tokens } from "../../lib/format";
import { buildmix, type Lanerow, type Lightcompare, type Providerrow, type Tierrow } from "./sub/trackmix";

let {
  dashboard,
  opengroup,
  openagent,
}: {
  dashboard: Dashboard;
  opengroup?: (id: string) => void;
  openagent?: (groupid: string, agentid: string) => void;
} = $props();

let mix = $derived(buildmix(dashboard.usage));
let canary = $derived(dashboard.canary_comparison);
let hascanary = $derived(Boolean(canary && (canary.canary.groups > 0 || canary.control.groups > 0)));
let alerts = $derived(dashboard.tier_overprovisioning_alerts ?? []);
let canarydelta = $derived.by(() => {
  if (!canary) return null;
  const a = canary.canary.avg_billable_per_task;
  const b = canary.control.avg_billable_per_task;
  if (a <= 0 || b <= 0) return null;
  const ratio = b / a;
  return {
    leaner: ratio >= 1,
    text:
      ratio >= 1
        ? `Canary ${tokens(a)}/task vs Control ${tokens(b)}/task · ${ratio.toFixed(1)}x leaner`
        : `Canary ${tokens(a)}/task vs Control ${tokens(b)}/task · ${(a / b).toFixed(1)}x heavier`,
  };
});
let offloadbadge = $derived.by(() => {
  const share = mix.totalsettled > 0 ? " (" + percent(mix.offload.taskshare) + ")" : "";
  return "Valid Offload · " + mix.offload.tasks + " first-pass" + share + " · " + tokens(mix.offload.billable);
});

function comparebadge(compare: Lightcompare) {
  const left = compare.extlabel + " " + tokens(compare.extbillable) + "/task";
  const right = compare.sublabel + " " + tokens(compare.subbillable) + "/task";
  const delta =
    compare.ratio >= 1
      ? compare.ratio.toFixed(1) + "x leaner"
      : (compare.extbillable / Math.max(1, compare.subbillable)).toFixed(1) + "x heavier";
  return left + " vs " + right + " · " + delta;
}

function lanelabel(row: Lanerow, share: number) {
  return row.label + " · " + percent(share) + " · " + row.turns + " turns · Avg " + duration(row.avgms);
}

function tierlabel(row: Tierrow) {
  return row.label + " · " + row.turns + " turns · Avg " + duration(row.avgms);
}

function providerlabel(row: Providerrow) {
  const rate = row.rate === null ? "— first-pass" : percent(row.rate) + " first-pass";
  return row.label + " · " + row.turns + " turns · " + row.settled + " settled (" + rate + ")";
}

function ratetone(row: Tierrow) {
  if (row.warn) return "warn";
  if (row.rate !== null && row.rate >= 0.75) return "ok";
  return "neutral";
}

function tiertone(row: Tierrow) {
  if (row.warn) return "warn";
  if (row.light) return "ok";
  return "accent";
}
</script>

{#snippet lanebadges()}
  <Line flow="fold" gap="0.3rem">
    <Tag tone={mix.offload.tasks > 0 ? "ok" : "neutral"}>{offloadbadge}</Tag>
    {#if mix.offload.wasted > 0}
      <Tag tone="warn">Wasted {tokens(mix.offload.wasted)}</Tag>
    {/if}
    {#if mix.fallback}
      <Tag>Harness fallback</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet settledmeters()}
  {#each mix.lanes as row (row.key)}
    <Meter
      label={row.label + " · " + percent(row.taskshare) + " · " + row.firstpass + " first-pass"}
      value={row.settled}
      max={mix.totalsettled}
      tone={row.key === "external_api" ? "ok" : "accent"}
    />
  {/each}
{/snippet}

{#snippet lanecard()}
  <Card mark={mix.offload.tasks > 0 ? "ok" : "accent"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Track Mix · Subscription vs External API</Text>
      {@render lanebadges()}
    </Line>
    <Rule label="Settled Tasks Share" />
    {#if mix.totalsettled > 0}
      {@render settledmeters()}
    {:else}
      <Text kind="muted">No settled tasks attributed across lanes yet.</Text>
    {/if}
    <Rule label="Billable Tokens Share" />
    {#each mix.lanes as row (row.key)}
      <Meter
        label={lanelabel(row, row.tokenshare)}
        value={row.billable}
        max={Math.max(1, mix.totalbillable)}
        format={tokens}
        tone={row.key === "external_api" ? "ok" : "accent"}
      />
    {:else}
      <Text kind="muted">No lane token telemetry yet.</Text>
    {/each}
  </Card>
{/snippet}

{#snippet tieritem(row: Tierrow)}
  <Stack gap="0.25rem">
    <Meter label={tierlabel(row)} value={row.billable} max={mix.maxtier} format={tokens} tone={tiertone(row)} />
    <Line flow="fold" gap="0.3rem">
      {#if row.light}
        <Tag tone={row.warn ? "warn" : "accent"}>Light Offload</Tag>
      {/if}
      <Tag tone={ratetone(row)}>
        {row.settled} settled · {row.rate === null ? "— first-pass" : percent(row.rate) + " first-pass"}
      </Tag>
      <Tag tone={row.repairs > 0 ? "warn" : "neutral"}>{row.repairs} repairs</Tag>
      <Tag>Billable {tokens(row.billable)}</Tag>
      {#if row.billablepertask !== null}
        <Tag tone={row.light ? "ok" : "neutral"}>{tokens(row.billablepertask)}/task</Tag>
      {/if}
      {#if row.mspertask !== null}
        <Tag>{duration(row.mspertask)}/task</Tag>
      {/if}
      <Tag tone={row.wasted > 0 ? "warn" : "neutral"}>Wasted {tokens(row.wasted)}</Tag>
      {#if row.warn}
        <Tag tone="warn">Guardrail: first-pass &lt; 75%</Tag>
      {/if}
    </Line>
  </Stack>
{/snippet}

{#snippet tierbadges()}
  <Line flow="fold" gap="0.3rem">
    {#if mix.lightcompare}
      <Tag tone={mix.lightcompare.ratio >= 1 ? "ok" : "warn"}>{comparebadge(mix.lightcompare)}</Tag>
    {/if}
    {#if mix.anywarn}
      <Tag tone="warn">Guardrail warning</Tag>
    {:else}
      <Tag tone="accent">{mix.tiers.length} slices</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet tiercard()}
  <Card mark={mix.anywarn ? "warn" : "ok"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Tier × Lane Comparison</Text>
      {@render tierbadges()}
    </Line>
    {#each mix.tiers as row (row.key)}
      {@render tieritem(row)}
    {:else}
      <Text kind="muted">No lane × tier attribution yet.</Text>
    {/each}
  </Card>
{/snippet}

{#snippet provideritem(row: Providerrow)}
  <Stack gap="0.25rem">
    <Meter label={providerlabel(row)} value={row.billable} max={mix.maxprovider} format={tokens} tone="ok" />
    <Line flow="fold" gap="0.3rem">
      <Tag>{row.turns} turns</Tag>
      <Tag tone={row.rate !== null && row.rate < 0.75 && row.settled >= 5 ? "warn" : "ok"}>
        {row.settled} settled · {row.rate === null ? "—" : percent(row.rate)}
      </Tag>
      <Tag>Billable {tokens(row.billable)}</Tag>
      {#if row.billablepertask !== null}
        <Tag tone="ok">{tokens(row.billablepertask)}/task</Tag>
      {/if}
      {#if row.mspertask !== null}
        <Tag>{duration(row.mspertask)}/task</Tag>
      {/if}
      <Tag>Avg {duration(row.avgms)}</Tag>
    </Line>
  </Stack>
{/snippet}

{#snippet providercard()}
  <Card mark="ok">
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">External Providers Attribution</Text>
      <Tag tone="accent">{mix.providers.length} active</Tag>
    </Line>
    {#each mix.providers as row (row.key)}
      {@render provideritem(row)}
    {/each}
  </Card>
{/snippet}

{#snippet cohortblock(title: string, cohort: Canarycohort, kind: "canary" | "control")}
  {@const warn = kind === "canary" && cohort.settled_tasks >= 5 && cohort.first_pass_rate < 0.75}
  <Stack gap="0.35rem">
    <Line flow="fold" justify="space-between" gap="0.35rem">
      <Text kind="heading" as="span">{title}</Text>
      <Tag tone={kind === "canary" ? "warn" : "accent"}>{cohort.groups} groups</Tag>
    </Line>
    <Meter
      label={"First-pass · " +
        percent(cohort.first_pass_rate) +
        " (" +
        cohort.first_pass_tasks +
        "/" +
        cohort.settled_tasks +
        ")"}
      value={Math.round(cohort.first_pass_rate * 100)}
      max={100}
      tone={warn ? "warn" : kind === "canary" ? "ok" : "accent"}
    />
    <Line flow="fold" gap="0.3rem">
      <Tag tone={warn ? "warn" : "ok"}>{cohort.settled_tasks} settled</Tag>
      <Tag tone={cohort.repair_tasks > 0 ? "warn" : "neutral"}>
        {cohort.repair_tasks} repairs ({percent(cohort.repair_rate)})
      </Tag>
      <Tag>Avg {duration(cohort.avg_duration_ms)}</Tag>
      <Tag tone={kind === "canary" ? "ok" : "neutral"}>{tokens(cohort.avg_billable_per_task)}/task</Tag>
      <Tag>Billable {tokens(cohort.billable_tokens)}</Tag>
    </Line>
  </Stack>
{/snippet}

{#snippet canarycard(data: NonNullable<Dashboard["canary_comparison"]>)}
  <Card mark={canarydelta?.leaner === false ? "warn" : "ok"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Canary vs Control · Light-First Routing</Text>
      {#if canarydelta}
        <Tag tone={canarydelta.leaner ? "ok" : "warn"}>{canarydelta.text}</Tag>
      {/if}
    </Line>
    <Grid columns={2}>
      {@render cohortblock("Canary (routing:light-canary)", data.canary, "canary")}
      {@render cohortblock("Control (Standard)", data.control, "control")}
    </Grid>
  </Card>
{/snippet}

{#snippet alertitem(row: Tieralert)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.35rem">
      <Tag tone="warn">{row.kind}</Tag>
      <Tag>{row.group_title}</Tag>
      {#if row.agent_name}
        <Tag tone="neutral">{row.agent_name}</Tag>
      {/if}
      <Text kind="muted">{row.detail}</Text>
    </Line>
    {#if row.agent_id && openagent}
      <Button size="sm" kind="ghost" label="Inspect" onclick={() => openagent(row.group_id, row.agent_id!)} />
    {:else if opengroup}
      <Button size="sm" kind="ghost" label="Open" onclick={() => opengroup(row.group_id)} />
    {/if}
  </Line>
{/snippet}

{#snippet alertscard()}
  <Card compact mark="warn">
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading">Tier Overprovisioning Alerts</Text>
      <Tag tone="warn">{alerts.length} alerts</Tag>
    </Line>
    <Stack gap="0.35rem">
      {#each alerts as row, idx (row.group_id + "-" + (row.agent_id ?? idx))}
        {@render alertitem(row)}
      {/each}
    </Stack>
  </Card>
{/snippet}

<Stack gap="0.75rem">
  <Grid columns={2}>
    {@render lanecard()}
    {@render tiercard()}
  </Grid>
  {#if hascanary && canary}
    {@render canarycard(canary)}
  {/if}
  {#if alerts.length > 0}
    {@render alertscard()}
  {/if}
  {#if mix.providers.length > 0}
    {@render providercard()}
  {/if}
</Stack>
