<script lang="ts">
import type {
  Channelmetric,
  Channeloverview,
  Channelrule,
  Circuitmode,
  Dashboardwindow,
  Group,
} from "@workshop/client";
import { EventStream } from "@workshop/client";
import {
  Button,
  Card,
  Empty,
  Grid,
  Line,
  Note,
  Pane,
  Segment,
  Stack,
  Tag,
  Text,
  telemetryscope,
} from "@workshop/components";
import { tokens } from "../lib/format";
import type { Store } from "../lib/store";
import Windowpick from "../window/Windowpick.svelte";
import { windowlabel } from "../window/kpi";
import Channelcard from "./Channelcard.svelte";
import Editorial from "./Editorial.svelte";
import Mirror from "./Mirror.svelte";
import { demooverview, demorules, emptyoverview } from "./demo";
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
import { loadoverview, loadrules, switchcircuit, togglechannel } from "./service";

type Channeltab = "mirror" | "telemetry";

let {
  store,
  window = $bindable("24h"),
  groups = [],
  initial,
  initialrules,
  initialtab = "mirror",
  unavailable = false,
  opengroup,
}: {
  store?: Store;
  window?: Dashboardwindow;
  groups?: Group[];
  initial?: Channeloverview;
  initialrules?: Record<string, Channelrule[]>;
  initialtab?: Channeltab;
  unavailable?: boolean;
  opengroup?: (id: string) => void;
} = $props();

telemetryscope({ surface: "channels", group_id: null });

const taboptions: Array<{ label: string; value: Channeltab }> = [
  { label: "Mirror", value: "mirror" },
  { label: "Telemetry", value: "telemetry" },
];

let chosentab = $state<Channeltab | null>(null);
let tab = $derived<Channeltab>(chosentab ?? initialtab);
let refreshkey = $state(0);

function settab(next: string) {
  if (next === "mirror" || next === "telemetry") chosentab = next;
}

let status = $state<"ready" | "unavailable" | "error">("ready");
let error = $state("");
let busy = $state(false);
let pendingid = $state("");
let loaded = $state.raw<Channeloverview | null>(null);
let rulesmap = $state<Record<string, Channelrule[]>>({});
let rulesmissing = $state<Record<string, boolean>>({});
let seq = 0;

let overview = $derived(initial ?? loaded ?? (store?.api ? emptyoverview(window) : demooverview(window)));
let summary = $derived(overview.summary);
let admitted = $derived(summaryadmitted(summary));
let filtered = $derived(summaryfiltered(summary));
let dropped = $derived(summarydropped(summary));
let missing = $derived(unavailable || status === "unavailable");

function rulesfor(id: string): Channelrule[] {
  if (initialrules && id in initialrules) return initialrules[id];
  if (id in rulesmap) return rulesmap[id];
  return store?.api ? [] : demorules(id);
}

async function fetchrules(target: Store | undefined, channels: Channelmetric[], active: number) {
  const entries = await Promise.all(channels.map(async (row) => [row.id, await loadrules(target, row.id)] as const));
  if (active !== seq) return;
  const nextrules: Record<string, Channelrule[]> = {};
  const nextmissing: Record<string, boolean> = {};
  for (const [id, result] of entries) {
    nextrules[id] = result.rules;
    nextmissing[id] = result.unavailable;
  }
  rulesmap = nextrules;
  rulesmissing = nextmissing;
}

async function reload(range: Dashboardwindow = window) {
  const active = ++seq;
  busy = true;
  const result = await loadoverview(store, range);
  if (active !== seq) return;
  status = result.status;
  error = result.message ?? "";
  loaded = result.overview;
  busy = false;
  if (result.status === "ready" && result.overview.channels.length) {
    void fetchrules(store, result.overview.channels, active);
  }
}

function pickwindow(next: Dashboardwindow) {
  window = next;
  if (!initial) void reload(next);
}

async function oncircuit(id: string, mode: Circuitmode) {
  pendingid = id;
  const next = await switchcircuit(store, overview, id, mode);
  if (next) loaded = next;
  pendingid = "";
}

async function ontoggle(channel: Channelmetric) {
  pendingid = channel.id;
  const next = await togglechannel(store, overview, channel);
  if (next) loaded = next;
  pendingid = "";
}

$effect(() => {
  if (initial || unavailable) return;
  void reload(window);
});

$effect(() => {
  if (initial || unavailable || !store?.api || typeof EventSource === "undefined") return;
  const stream = new EventStream(store.api.base, store.data.seq, "sse");
  const stop = stream.subscribe((event) => {
    const type = String(event.payload.type);
    if (type === "channel_changed" || type === "channel_ingress") {
      refreshkey += 1;
      void reload(window);
    }
  });
  return () => stop();
});

function updaterules(channelid: string, rules: Channelrule[]) {
  rulesmap = { ...rulesmap, [channelid]: rules };
}
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.6rem">
    <Stack gap="0.2rem">
      <Line gap="0.5rem">
        <Text kind="title">Channels</Text>
        <Tag>{summary.total_channels}</Tag>
      </Line>
      <Text kind="muted"> Bot connection health, inbound messages, outbound replies and billable channel cost. </Text>
    </Stack>
    <Line flow="fold" gap="0.5rem">
      <Segment label="Channels view" options={taboptions} bind:value={() => tab, settab} />
      <Windowpick bind:value={window} change={pickwindow} />
      <Button size="sm" icon="refresh" label="Refresh" {busy} onclick={() => reload(window)} />
    </Line>
  </Line>
{/snippet}

{#snippet deliverytags()}
  <Line flow="fold" gap="0.25rem">
    <Tag>{ephemeralapplied(summary)} live-card updates</Tag>
    <Tag tone={messagepending(summary) ? "accent" : "neutral"}>{messagepending(summary)} pending</Tag>
    <Tag tone={messagefailed(summary) ? "danger" : "neutral"}>{messagefailed(summary)} failed</Tag>
    <Tag tone={messageunknown(summary) ? "danger" : "neutral"} dot={messageunknown(summary) > 0}>
      {messageunknown(summary)} unknown
    </Tag>
  </Line>
{/snippet}

{#snippet summarystrip()}
  <Grid columns={4} gap="0.75rem">
    <Card compact mark={summary.degraded_channels ? "danger" : summary.connected_channels ? "ok" : "neutral"}>
      <Text kind="label">Bots Online</Text>
      <Text kind="metric">{summary.connected_channels} / {summary.total_channels}</Text>
      <Text kind="muted">{summary.degraded_channels} degraded · {summary.paused_channels} paused</Text>
    </Card>
    <Card compact mark={dropped > 0 ? droptone(dropped) : "ok"}>
      <Text kind="label">Inbound Messages</Text>
      <Text kind="metric">{admitted} admitted</Text>
      <Text kind="muted">{filtered} ignored (unrouted/static) · {dropped} shed/blocked</Text>
    </Card>
    <Card
      compact
      mark={messageunknown(summary) || messagefailed(summary) ? "danger" : messagepending(summary) ? "warn" : "ok"}
    >
      <Text kind="label">Outbound Replies</Text>
      <Text kind="metric">{messageapplied(summary)} replies</Text>
      {@render deliverytags()}
    </Card>
    <Card compact mark="accent">
      <Text kind="label">Channel Cost (Billable)</Text>
      <Text kind="metric">{tokens(billabletokens(summary))} billable</Text>
      <Text kind="muted">{attributedturns(summary)} LLM turns · {windowlabel(window)}</Text>
    </Card>
  </Grid>
{/snippet}

{#snippet channelgrid()}
  <Grid columns={2} gap="0.75rem">
    {#each overview.channels as channel (channel.id)}
      <Channelcard
        {channel}
        rules={rulesfor(channel.id)}
        rulesunavailable={Boolean(rulesmissing[channel.id])}
        busy={pendingid === channel.id}
        {oncircuit}
        {ontoggle}
      />
      <Editorial {store} channelid={channel.id} />
    {/each}
  </Grid>
{/snippet}

<Pane
  label="Channels"
  skin="ground"
  flow={tab === "mirror" && !missing && !(status === "error" && error) ? "fill" : "stack"}
  {head}
>
  {#if missing}
    <Note tone="warn">
      Channels overview endpoint is unavailable on this daemon version (HTTP 404). Upgrade workshopd to inspect live bot
      metrics.
    </Note>
    <Empty
      icon="channel"
      title="Channel telemetry unavailable"
      hint="This daemon does not expose /api/v1/channels/overview yet."
    >
      <Button size="sm" icon="refresh" label="Retry" {busy} onclick={() => reload(window)} />
    </Empty>
  {:else if status === "error" && error}
    <Note tone="danger">{error}</Note>
  {:else if tab === "mirror"}
    <Mirror
      {store}
      channels={overview.channels}
      {groups}
      rulesmap={initialrules ?? rulesmap}
      busyid={pendingid}
      {refreshkey}
      {ontoggle}
      {opengroup}
      onrules={updaterules}
    />
  {:else}
    {@render summarystrip()}
    {#if overview.channels.length}
      {@render channelgrid()}
    {:else}
      <Empty
        icon="channel"
        title="No channels configured"
        hint="Configure a Feishu channel via workshop CLI to monitor ingress, circuit breakers and deliveries."
      />
    {/if}
  {/if}
</Pane>
