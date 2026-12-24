<script lang="ts">
import type { Dashboard, Firingalert, Snapshot } from "@workshop/client";
import { Button, Card, Grid, Line, Stack, Tag, Text } from "@workshop/components";
import { datetime } from "../lib/format";

let {
  data,
  dashboard,
  openagent,
  opengroup,
  opentab,
}: {
  data: Snapshot;
  dashboard: Dashboard;
  openagent?: (groupid: string, agentid: string) => void;
  opengroup?: (id: string) => void;
  opentab?: (next: "operations" | "telemetry") => void;
} = $props();
let alerts = $derived(dashboard.command?.alerts);
let total = $derived(alerts?.firing_total ?? 0);
let high = $derived(alerts?.firing_high ?? 0);
let warn = $derived(alerts?.firing_warn ?? Math.max(0, total - high));
let resolved = $derived(alerts?.resolved_window ?? 0);
let suppressed = $derived(alerts?.suppressed_occurrences_window ?? 0);
let calm = $derived(
  `All clear · 0 firing alerts · ${resolved} resolved · ${suppressed} duplicate wakes suppressed in window`,
);
let secretary = $derived(
  data.secretary?.group_id ?? data.groups.find((row) => row.leader_agent_id === null)?.id ?? data.groups[0]?.id ?? "",
);
let friction = $derived(
  [
    dashboard.fleet.error_agents > 0 ? `${dashboard.fleet.error_agents} error agents` : "",
    (dashboard.fleet.inbox_timeouts ?? 0) > 0 ? `${dashboard.fleet.inbox_timeouts} inbox timeouts` : "",
    (dashboard.fleet.stalled_turns?.length ?? 0) > 0 ? `${dashboard.fleet.stalled_turns?.length} stalled turns` : "",
    (dashboard.human_turn_latency?.slow_count ?? 0) > 0
      ? `${dashboard.human_turn_latency?.slow_count} slow human turns`
      : "",
    (dashboard.leader_tool_streak_alerts?.over_budget_turns ?? 0) > 0
      ? `${dashboard.leader_tool_streak_alerts?.over_budget_turns} leader streak alerts`
      : "",
    (dashboard.tier_overprovisioning_alerts?.length ?? 0) > 0
      ? `${dashboard.tier_overprovisioning_alerts?.length} tier overprovisioning`
      : "",
  ].filter(Boolean),
);
function deputylabel(row: { agent_name: string; firing_total?: number; firing_count?: number }) {
  return `${row.agent_name} · ${row.firing_total ?? row.firing_count ?? 0} firing`;
}

function age(row: Firingalert) {
  const stamp = row.last_seen_at ?? row.fired_at ?? row.updated_at ?? row.created_at;
  return stamp ? datetime(stamp) : "recent";
}
</script>

{#snippet deputybadges(deputy: {
  firing_high?: number;
  high_count?: number;
  resolved_window?: number;
  resolved_count?: number;
})}
  {#if (deputy.firing_high ?? deputy.high_count ?? 0) > 0}
    <Tag tone="danger">{deputy.firing_high ?? deputy.high_count} high</Tag>
  {/if}
  <Tag tone="ok">{deputy.resolved_window ?? deputy.resolved_count ?? 0} resolved</Tag>
{/snippet}

{#snippet deputybutton(deputy: {
  agent_id: string;
  agent_name: string;
  group_id?: string | null;
  firing_total?: number;
  firing_count?: number;
})}
  <Button
    size="sm"
    kind="ghost"
    label={deputylabel(deputy)}
    onclick={() => openagent?.(deputy.group_id ?? secretary, deputy.agent_id)}
  />
{/snippet}

{#snippet firingmeta(row: Firingalert)}
  {#if row.occurrences}
    <Tag>{row.occurrences} occurrences</Tag>
  {/if}
  {#if row.group_id}
    <Button size="sm" kind="ghost" label={row.group_title ?? row.group_id} onclick={() => opengroup?.(row.group_id!)} />
  {/if}
  {#if row.routed_agent_id ?? row.deputy_agent_id}
    <Button
      size="sm"
      kind="ghost"
      label={row.routed_agent_name ?? row.deputy_name ?? row.routed_agent_id ?? row.deputy_agent_id!}
      onclick={() => openagent?.(row.group_id ?? secretary, row.routed_agent_id ?? row.deputy_agent_id!)}
    />
  {/if}
{/snippet}

{#snippet firinghead(row: Firingalert)}
  <Line flow="fold" gap="0.35rem"
    ><Tag tone={row.severity === "high" ? "danger" : "warn"}>{row.severity}</Tag><Tag>{row.kind}</Tag
    ><Text>{row.summary}</Text></Line
  >
{/snippet}

{#snippet actions()}
  {#if opentab}
    <Line flow="fold" gap="0.3rem">
      <Button size="sm" kind="ghost" label="Operations ↗" onclick={() => opentab("operations")} />
      <Button size="sm" kind="ghost" label="Telemetry ↗" onclick={() => opentab("telemetry")} />
    </Line>
  {/if}
{/snippet}
<Stack gap="0.6rem">
  <Line flow="fold" justify="space-between" gap="0.5rem"
    ><Text kind="heading">Internal Alerts &amp; Deputy Triage</Text>{@render actions()}</Line
  >
  {#if total === 0}
    <Card compact mark="ok"
      ><Text>{calm}</Text>{#if friction.length}
        <Text kind="muted">{friction.join(" · ")}</Text>
      {/if}</Card
    >
  {:else}
    <Grid columns={3} gap="0.6rem">
      <Card compact mark="danger"
        ><Text kind="label">Firing (High / Warn)</Text><Text kind="metric">{total} ({high} / {warn})</Text></Card
      >
      <Card compact mark="warn"
        ><Text kind="label">Suppressed / Deduped</Text><Text kind="metric">{suppressed}</Text></Card
      >
      <Card compact mark="ok"><Text kind="label">Resolved (window)</Text><Text kind="metric">{resolved}</Text></Card>
    </Grid>
  {/if}
  {#if alerts?.by_deputy?.length}
    <Line flow="fold" gap="0.35rem">
      {#each alerts.by_deputy as deputy, index (deputy.agent_id + "-" + index)}
        {@render deputybutton(deputy)}
        {@render deputybadges(deputy)}
      {/each}
    </Line>
  {/if}
  {#each alerts?.recent_firing ?? [] as row, index (row.id + "-" + index)}
    <Card compact mark={row.severity === "high" ? "danger" : "warn"}>
      <Line flow="fold" justify="space-between" gap="0.5rem"
        >{@render firinghead(row)}<Text kind="muted">{age(row)}</Text></Line
      >
      <Line flow="fold" gap="0.35rem">{@render firingmeta(row)}</Line>
    </Card>
  {/each}
</Stack>
