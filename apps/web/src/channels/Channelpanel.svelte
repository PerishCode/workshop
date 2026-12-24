<script lang="ts">
import type { Channeloverview, Dashboardwindow } from "@workshop/client";
import { Button, Card, Grid, Icon, Line, Note, Stack, Tag, Text } from "@workshop/components";
import { tokens } from "../lib/format";
import type { Store } from "../lib/store";
import { windowlabel } from "../window/kpi";
import { demooverview, emptyoverview } from "./demo";
import {
  attributedturns,
  billabletokens,
  droptone,
  ephemeralapplied,
  messageapplied,
  messagefailed,
  messagepending,
  messageunknown,
  summaryadmitted,
  summarydropped,
  summaryfiltered,
} from "./metrics";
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
let admitted = $derived(summaryadmitted(summary));
let filtered = $derived(summaryfiltered(summary));
let dropped = $derived(summarydropped(summary));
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
  messageunknown(summary) > 0 || messagefailed(summary) > 0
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

{#snippet header()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.45rem">
      <Icon name="channel" size={16} />
      <Text kind="heading" as="span">Bots & Channels</Text>
      {#if missing}
        <Tag tone="neutral">Unavailable</Tag>
      {/if}
    </Line>
    {#if openchannels}
      <Button size="sm" icon="channel" label="Open Channels" kind="secondary" onclick={openchannels} />
    {/if}
  </Line>
{/snippet}

{#snippet deliverypills()}
  <Line flow="fold" gap="0.3rem">
    <Tag tone="ok">{messageapplied(summary)} replies</Tag>
    <Tag tone={ephemeralapplied(summary) ? "neutral" : "neutral"}>{ephemeralapplied(summary)} live-card updates</Tag>
    <Tag tone={messagepending(summary) ? "accent" : "neutral"}>{messagepending(summary)} pending</Tag>
    <Tag tone={messagefailed(summary) ? "danger" : "neutral"}>{messagefailed(summary)} failed</Tag>
    {#if summary.deliveries_failed !== messagefailed(summary)}
      <Tag tone="danger">{summary.deliveries_failed} total failures</Tag>
    {/if}
    <Tag tone={messageunknown(summary) ? "danger" : "neutral"} dot={messageunknown(summary) > 0}>
      {messageunknown(summary)} unknown
    </Tag>
  </Line>
{/snippet}

{#snippet metrics()}
  <Grid columns={4} gap="0.6rem">
    <Card compact mark={healthtone}>
      <Text kind="label">Bots Online</Text>
      <Text kind="metric">{summary.connected_channels} / {summary.total_channels}</Text>
      <Text kind="muted">{summary.degraded_channels} degraded · {summary.paused_channels} paused</Text>
    </Card>
    <Card compact mark={dropped > 0 ? droptone(dropped) : "ok"}>
      <Text kind="label">Inbound Messages</Text>
      <Text kind="metric">{admitted} admitted</Text>
      <Text kind="muted">{filtered} ignored (unrouted/static) · {dropped} shed/blocked</Text>
    </Card>
    <Card compact mark={deliverytone}>
      <Text kind="label">Outbound Replies</Text>
      <Text kind="metric">{messageapplied(summary)} replies</Text>
      {@render deliverypills()}
    </Card>
    <Card compact mark="accent">
      <Text kind="label">Channel Cost (Billable)</Text>
      <Text kind="metric">{tokens(billabletokens(summary))} billable</Text>
      <Text kind="muted">{attributedturns(summary)} LLM turns · {windowlabel(window)}</Text>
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
    {/if}
  </Stack>
</Card>
