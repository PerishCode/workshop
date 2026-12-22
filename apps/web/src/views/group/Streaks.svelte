<script lang="ts">
import { Button, Card, Grid, Line, Meter, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Categorystats, Operationsmetrics, Streakbucket, Topstreak } from "@workshop/client";
import { duration, percent } from "../../lib/format";

let {
  operations,
  openagent,
}: {
  operations?: Operationsmetrics;
  openagent?: (agentid: string) => void;
} = $props();

const order = ["1", "2-3", "4-6", "7+"];

let ops = $derived(
  operations ?? {
    total_ops: 0,
    total_streaks: 0,
    total_duration_ms: 0,
    ge4_ops_ratio: 0,
    ge4_duration_ratio: 0,
    avg_serial_waves: 0,
    serial_streak_ops_ratio: 0,
    buckets: [],
    by_category: [],
    top_streaks: [],
  },
);

let buckets = $derived.by(() => {
  const bykey = new Map(ops.buckets.map((row) => [row.bucket, row]));
  return order.map(
    (bucket): Streakbucket =>
      bykey.get(bucket) ?? {
        bucket,
        streaks: 0,
        ops: 0,
        duration_ms: 0,
        ops_ratio: 0,
        duration_ratio: 0,
      },
  );
});

let ge4tone = $derived<"danger" | "warn" | "ok">(
  ops.ge4_ops_ratio >= 0.5 ? "danger" : ops.ge4_ops_ratio >= 0.3 ? "warn" : "ok",
);

function buckettone(bucket: string): "ok" | "accent" | "warn" | "danger" {
  if (bucket === "7+") return "danger";
  if (bucket === "4-6") return "warn";
  if (bucket === "2-3") return "accent";
  return "ok";
}

function bucketlabel(row: Streakbucket) {
  return (
    "Len " +
    row.bucket +
    " · " +
    row.streaks +
    " streaks · " +
    duration(row.duration_ms) +
    " (" +
    percent(row.duration_ratio) +
    ") · " +
    percent(row.ops_ratio) +
    " ops"
  );
}
</script>

{#snippet summary()}
  <Line flow="fold" justify="space-between" gap="0.45rem">
    <Text kind="heading">Operation Streaks</Text>
    <Line flow="fold" gap="0.35rem">
      <Tag tone={ge4tone}>4+ ops {percent(ops.ge4_ops_ratio)}</Tag>
      <Tag tone={ops.ge4_duration_ratio >= 0.3 ? "warn" : "neutral"}>4+ time {percent(ops.ge4_duration_ratio)}</Tag>
      <Tag>Avg {ops.avg_serial_waves.toFixed(1)} waves</Tag>
      <Tag tone={ops.serial_streak_ops_ratio >= 0.25 ? "warn" : "neutral"}>
        Serial 3+ {percent(ops.serial_streak_ops_ratio)}
      </Tag>
      <Tag>{ops.total_ops} ops · {ops.total_streaks} streaks · {duration(ops.total_duration_ms)}</Tag>
    </Line>
  </Line>
{/snippet}

{#snippet categorycard(row: Categorystats)}
  <Card compact>
    <Line flow="fold" justify="space-between" gap="0.35rem">
      <Tag tone="accent">{row.category}</Tag>
      <Text kind="mono">{row.ops} ops · {duration(row.duration_ms)}</Text>
    </Line>
    <Line flow="fold" gap="0.35rem">
      <Tag tone={row.streak_ge3_ops_ratio >= 0.5 ? "warn" : "neutral"}>
        3+ ops {percent(row.streak_ge3_ops_ratio)}
      </Tag>
      <Tag>3+ time {percent(row.streak_ge3_duration_ratio)}</Tag>
      <Tag>{row.avg_serial_waves.toFixed(1)} waves</Tag>
    </Line>
  </Card>
{/snippet}

{#snippet topcard(row: Topstreak)}
  <Card compact>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line flow="fold" gap="0.35rem">
        <Text kind="heading" as="span">{row.agent_name}</Text>
        <Tag tone="accent">{row.category}</Tag>
        <Tag tone={row.ops >= 7 ? "danger" : row.ops >= 4 ? "warn" : "neutral"}>{row.ops} ops</Tag>
        <Tag tone={row.serial_waves >= 3 ? "warn" : "neutral"}>{row.serial_waves} waves</Tag>
        <Text kind="mono">{duration(row.duration_ms)}</Text>
      </Line>
      {#if openagent}
        <Button size="sm" kind="ghost" label="Inspect" onclick={() => openagent(row.agent_id)} />
      {/if}
    </Line>
  </Card>
{/snippet}

{#snippet bucketlist()}
  <Stack gap="0.4rem">
    {#each buckets as row (row.bucket)}
      <Meter label={bucketlabel(row)} value={row.ops} max={Math.max(1, ops.total_ops)} tone={buckettone(row.bucket)} />
    {/each}
  </Stack>
{/snippet}

{#snippet categorylist()}
  {#if ops.by_category.length}
    <Grid columns={2}>
      {#each ops.by_category as row (row.category)}
        {@render categorycard(row)}
      {/each}
    </Grid>
  {:else}
    <Text kind="muted">No categorized operations recorded yet.</Text>
  {/if}
{/snippet}

{#snippet toplist()}
  <Stack gap="0.4rem">
    {#each ops.top_streaks.slice(0, 5) as row, index (row.turn_id + "-" + index)}
      {@render topcard(row)}
    {:else}
      <Text kind="muted">No multi-op streaks recorded yet.</Text>
    {/each}
  </Stack>
{/snippet}

<Card mark={ge4tone}>
  <Stack gap="0.7rem">
    {@render summary()}
    <Rule label="Streak Buckets" />
    {@render bucketlist()}
    <Rule label="Category Matrix" />
    {@render categorylist()}
    <Rule label="Top 5 Streaks" />
    {@render toplist()}
  </Stack>
</Card>
