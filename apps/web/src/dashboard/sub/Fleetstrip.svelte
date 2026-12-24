<script lang="ts">
import type { Dashboard, Dashboardwindow } from "@workshop/client";
import { Card, Grid, Line, Stack, Tag, Text } from "@workshop/components";
import Usagekpi from "../../window/Usagekpi.svelte";
import { windowlabel } from "../../window/kpi";
import { duration } from "../../lib/format";

let { dashboard, window }: { dashboard: Dashboard; window?: Dashboardwindow } = $props();
let active = $derived(dashboard.fleet.active_agents ?? dashboard.fleet.live_leases ?? dashboard.fleet.total_agents);
let working = $derived(
  dashboard.fleet.working_agents ?? dashboard.fleet.live_leases ?? dashboard.fleet.streaming_agents,
);
let idle = $derived(dashboard.fleet.idle_agents ?? Math.max(0, active - working - dashboard.fleet.error_agents));
let open = $derived(dashboard.quality.active_open_tasks ?? dashboard.quality.open_tasks);
let awaiting = $derived(dashboard.quality.awaiting_review_tasks ?? 0);
let verified = $derived(dashboard.quality.verified_tasks ?? 0);
</script>

<Grid columns={4} gap="0.75rem">
  <Card compact mark="accent">
    <Text kind="label">Groups</Text>
    <Text kind="metric">{dashboard.fleet.active_groups} / {dashboard.fleet.total_groups}</Text>
    <Text kind="muted">Active / total</Text>
  </Card>
  <Card compact mark="ok">
    <Text kind="label">Runtime Agents</Text>
    <Text kind="metric">{active}</Text>
    <Line flow="fold" gap="0.25rem">
      <Tag tone="ok">Working {working}</Tag>
      <Tag tone="neutral">Idle {idle}</Tag>
      <Tag tone={dashboard.fleet.error_agents > 0 ? "danger" : "neutral"}>Error {dashboard.fleet.error_agents}</Tag>
    </Line>
    <Text kind="muted">Retired {dashboard.fleet.retired_agents ?? 0}</Text>
  </Card>
  <Card compact mark="warn">
    <Text kind="label">Tasks</Text>
    <Text kind="metric">{dashboard.quality.settled_tasks} / {dashboard.quality.total_tasks}</Text>
    <Line flow="fold" gap="0.25rem">
      <Tag tone="accent">Active Open {open}</Tag>
      <Tag tone="warn">Awaiting Review {awaiting}</Tag>
      <Tag tone="ok">Verified {verified}</Tag>
    </Line>
    <Text kind="muted">Repairs {dashboard.quality.total_repairs}</Text>
  </Card>
  <Card compact mark="neutral">
    <Text kind="label">Turns Ledger</Text>
    <Text kind="metric">{dashboard.usage.turns} turns</Text>
    <Text kind="muted">Avg {duration(dashboard.efficiency.avg_turn_ms)}</Text>
  </Card>
</Grid>
<Usagekpi usage={dashboard.usage} label={windowlabel(window)} />
