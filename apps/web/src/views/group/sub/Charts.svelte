<script lang="ts">
import type { Dashboard } from "@workshop/client";
import { Chart, Dashgrid, Panel } from "@workshop/chart";
import { Button, Line, Stack, Tag, Text } from "@workshop/components";
import { duration, percent, tokens } from "../../../lib/format";
import {
  efficiencyoption,
  frictioncount,
  hasusage,
  reliabilityoption,
  reliabilitytone,
  spendoption,
  streakchart,
  streaktone,
  tokenoption,
  topstreaks,
} from "../charts";

let {
  dashboard,
  openagent,
  loading = false,
}: {
  dashboard: Dashboard;
  openagent?: (agentid: string) => void;
  loading?: boolean;
} = $props();

let active = $derived(hasusage(dashboard));
let cachebadge = $derived(percent(dashboard.usage.cache_hit_rate) + " cache");
let totalbadge = $derived(tokens(dashboard.usage.total.total) + " · " + dashboard.usage.turns + " turns");
let streakbadge = $derived((dashboard.operations?.total_ops ?? 0) + " ops");
let friction = $derived(frictioncount(dashboard));
let qualitybadge = $derived(percent(dashboard.quality.first_pass_rate) + " first-pass");
let highlights = $derived(topstreaks(dashboard));
let hasops = $derived((dashboard.operations?.total_ops ?? 0) > 0);
let hasquality = $derived(dashboard.usage.by_harness.length > 0 || dashboard.quality.total_tasks > 0);
</script>

{#snippet streaktags()}
  <Line flow="fold" gap="0.3rem">
    {#each highlights as row, index (row.turn_id + "-" + index)}
      <Tag tone={streaktone(row.ops)}>
        {row.agent_name} · {row.category} {row.ops} ops ({row.serial_waves}w · {duration(row.duration_ms)})
      </Tag>
      {#if openagent}
        <Button size="sm" kind="ghost" label="Inspect" onclick={() => openagent(row.agent_id)} />
      {/if}
    {:else}
      <Text kind="muted">No multi-op streaks recorded yet.</Text>
    {/each}
  </Line>
{/snippet}

{#snippet qualitytags()}
  <Line flow="fold" gap="0.3rem">
    <Tag tone="ok">{dashboard.quality.settled_tasks}/{dashboard.quality.total_tasks} settled</Tag>
    <Tag tone={dashboard.quality.failed_turns ? "danger" : "neutral"}>{dashboard.quality.failed_turns} failed</Tag>
    <Tag tone={friction ? "warn" : "neutral"}>{friction} friction</Tag>
    <Tag>{(dashboard.efficiency.effective_concurrency ?? 0).toFixed(2)}x conc</Tag>
  </Line>
{/snippet}

<Dashgrid>
  <Panel
    span={4}
    title="Group Token Breakdown"
    subtitle="Input, cached, and output mix"
    badge={cachebadge}
    tone="accent"
  >
    <Chart
      option={tokenoption(dashboard)}
      height="13.5rem"
      {loading}
      empty={!active}
      emptytext="No token usage recorded for this group yet"
    />
  </Panel>

  <Panel
    span={8}
    title="Model / Harness Spend"
    subtitle="Turns and token attribution across models"
    badge={totalbadge}
    tone="ok"
  >
    <Chart
      option={spendoption(dashboard)}
      height="13.5rem"
      {loading}
      empty={!dashboard.usage.by_model.length && !dashboard.usage.by_harness.length}
      emptytext="No model or harness spend recorded yet"
    />
  </Panel>

  <Panel
    span={7}
    title="Operation Streaks"
    subtitle="Category volume by base vs 3+ streak ops"
    badge={streakbadge}
    tone={(dashboard.operations?.ge4_ops_ratio ?? 0) >= 0.4 ? "warn" : "neutral"}
  >
    <Stack gap="0.45rem">
      <Chart
        option={streakchart(dashboard)}
        height="13rem"
        {loading}
        empty={!hasops}
        emptytext="No operation streaks recorded yet"
      />
      {@render streaktags()}
    </Stack>
  </Panel>

  <Panel
    span={5}
    title="Delivery & Quality"
    subtitle="Harness reliability and task cycle"
    badge={qualitybadge}
    tone={reliabilitytone(dashboard)}
  >
    <Stack gap="0.45rem">
      <Chart
        option={dashboard.usage.by_harness.length ? reliabilityoption(dashboard) : efficiencyoption(dashboard)}
        height="13rem"
        {loading}
        empty={!hasquality}
        emptytext="No completed tasks or harness runs yet"
      />
      {@render qualitytags()}
    </Stack>
  </Panel>
</Dashgrid>
