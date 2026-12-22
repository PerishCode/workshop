<script lang="ts">
import type { Channeloverview, Dashboardwindow } from "@workshop/client";
import { Button, Card, Grid, Icon, Line, Meter, Note, Stack, Tag, Text } from "@workshop/components";
import { percent, tokens } from "../lib/format";
import type { Store } from "../lib/store";
import { windowlabel } from "../window/kpi";
import { demooverview, emptyoverview } from "./demo";
import { summaryratio, summaryshielded } from "./metrics";
import { loadoverview } from "./service";

let {
  store,
  window = "24h",
  initial,
  unavailable = false,
  openchannels,
}: {
  store?: Store;
  window?: Dashboardwindow;
  initial?: Channeloverview;
  unavailable?: boolean;
  openchannels?: () => void;
} = $props();

let status = $state<"ready" | "unavailable" | "error">("ready");
let error = $state("");
let loaded = $state.raw<Channeloverview | null>(null);
let seq = 0;

let overview = $derived(initial ?? loaded ?? (store?.api ? emptyoverview(window) : demooverview(window)));
let summary = $derived(overview.summary);
let shielded = $derived(summaryshielded(summary));
let ratio = $derived(summaryratio(summary));
let missing = $derived(unavailable || status === "unavailable");
let healthtone = $derived(
  summary.degraded_channels > 0
    ? ("danger" as const)
    : summary.connected_channels > 0
      ? ("ok" as const)
      : summary.paused_channels > 0
        ? ("warn" as const)
        : ("neutral" as const),
);
let deliverytone = $derived(
  summary.deliveries_unknown > 0 || summary.deliveries_failed > 0
    ? ("danger" as const)
    : summary.deliveries_pending > 0
      ? ("warn" as const)
      : ("ok" as const),
);

$effect(() => {
  if (initial || unavailable) return;
  const active = ++seq;
  const range = window;
  const target = store;
  void loadoverview(target, range).then((result) => {
    if (active !== seq) return;
    status = result.status;
    error = result.message ?? "";
    loaded = result.overview;
  });
});
</script>

{#snippet healthbadges()}
  {#if missing}
    <Tag tone="neutral">Unavailable</Tag>
  {:else}
    <Tag tone={healthtone} dot pulse={summary.connected_channels > 0}>
      {summary.connected_channels} / {summary.total_channels} online
    </Tag>
    {#if summary.degraded_channels > 0}
      <Tag tone="danger">{summary.degraded_channels} degraded</Tag>
    {/if}
    {#if summary.paused_channels > 0}
      <Tag tone="warn">{summary.paused_channels} paused</Tag>
    {/if}
  {/if}
{/snippet}

{#snippet header()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.45rem">
      <Icon name="channel" size={16} />
      <Text kind="heading" as="span">Bots & Channels</Text>
      {@render healthbadges()}
    </Line>
    {#if openchannels}
      <Button size="sm" icon="channel" label="Open Channels" kind="secondary" onclick={openchannels} />
    {/if}
  </Line>
{/snippet}

{#snippet deliverypills()}
  <Line flow="fold" gap="0.3rem">
    <Tag tone="ok">{summary.deliveries_applied} applied</Tag>
    <Tag tone={summary.deliveries_pending ? "accent" : "neutral"}>{summary.deliveries_pending} pending</Tag>
    <Tag tone={summary.deliveries_failed ? "danger" : "neutral"}>{summary.deliveries_failed} failed</Tag>
    <Tag tone={summary.deliveries_unknown ? "danger" : "neutral"} dot={summary.deliveries_unknown > 0}>
      {summary.deliveries_unknown} unknown
    </Tag>
  </Line>
{/snippet}

{#snippet metrics()}
  <Grid columns={4} gap="0.6rem">
    <Card compact mark={healthtone}>
      <Text kind="label">Bot Health</Text>
      <Text kind="metric">{summary.connected_channels} / {summary.total_channels}</Text>
      <Text kind="muted">{summary.degraded_channels} degraded · {summary.paused_channels} paused</Text>
    </Card>
    <Card compact mark={ratio >= 0.5 ? "ok" : "accent"}>
      <Text kind="label">Ingress Funnel</Text>
      <Text kind="metric">{percent(ratio)} shielded</Text>
      <Text kind="muted">{shielded} / {summary.ingress_total} 0-token · {summary.woke_turns} LLM wakes</Text>
    </Card>
    <Card compact mark={deliverytone}>
      <Text kind="label">Deliveries</Text>
      <Text kind="metric">{summary.deliveries_applied}</Text>
      {@render deliverypills()}
    </Card>
    <Card compact mark="accent">
      <Text kind="label">Bot Tokens</Text>
      <Text kind="metric">{tokens(summary.attributed_tokens)}</Text>
      <Text kind="muted">{summary.woke_turns} woke turns · {windowlabel(window)}</Text>
    </Card>
  </Grid>
{/snippet}

<Card>
  <Stack gap="0.6rem">
    {@render header()}
    {#if missing}
      <Note tone="warn">
        Channel overview API is unavailable on this daemon version. Upgrade workshopd to enable Bot & Channel telemetry.
      </Note>
    {:else if status === "error" && error}
      <Note tone="danger">{error}</Note>
    {:else}
      {@render metrics()}
      <Meter
        label="0-Token Offload Ratio (Static + Folded + Breaker + Quota Shed + Quarantined)"
        value={shielded}
        max={Math.max(1, summary.ingress_total)}
        tone={ratio >= 0.5 ? "ok" : "accent"}
      />
    {/if}
  </Stack>
</Card>
