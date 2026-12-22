<script lang="ts">
import { Card, Grid, Text } from "@workshop/components";
import type { Usagemetrics } from "@workshop/client";
import { percent, tokens } from "../lib/format";
import { billable, maxcontext, uncached } from "./kpi";

let { usage, label = "All time" }: { usage: Usagemetrics; label?: string } = $props();

let peak = $derived(maxcontext(usage));
let p90 = $derived(usage.p90_tokens_per_step ?? 0);
</script>

<Grid columns={4} gap="0.75rem">
  <Card compact mark="accent">
    <Text kind="label">Billable Tokens</Text>
    <Text kind="metric">{tokens(billable(usage))}</Text>
    <Text kind="muted">Uncached input + output · {label}</Text>
  </Card>
  <Card compact mark="ok">
    <Text kind="label">Uncached Input</Text>
    <Text kind="metric">{tokens(uncached(usage))}</Text>
    <Text kind="muted">{percent(usage.cache_hit_rate)} served from cache</Text>
  </Card>
  <Card compact mark={peak > 0 ? "warn" : "neutral"}>
    <Text kind="label">Max Context</Text>
    <Text kind="metric">{peak > 0 ? tokens(peak) : "—"}</Text>
    <Text kind="muted">Largest single-turn context</Text>
  </Card>
  <Card compact mark="neutral">
    <Text kind="label">Tokens / Step</Text>
    <Text kind="metric">{tokens(usage.avg_tokens_per_step ?? 0)}</Text>
    <Text kind="muted">{p90 > 0 ? "P90 " + tokens(p90) : "Average per step"}</Text>
  </Card>
</Grid>
