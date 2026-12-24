<script lang="ts">
import { Pane, Line, Segment, Stack, Text, Pick, Button, telemetryscope } from "@workshop/components";
import type {
  Dashboard,
  Dashboardwindow,
  Dashtab,
  Dispatch,
  Groupinspection,
  Quotasnapshot,
  Snapshot,
} from "@workshop/client";
import Governance from "../dashboard/Governance.svelte";
import Operations from "../dashboard/Operations.svelte";
import Overview from "../dashboard/Overview.svelte";
import Telemetry from "../dashboard/Telemetry.svelte";
import { livetasks } from "../dock/helpers";
import type { Store } from "../lib/store";
import Windowpick from "../window/Windowpick.svelte";
import { parsedashtab, readdashtab, writedashtab } from "../window/theme";

let {
  store,
  data,
  dashboard,
  quotaSnapshot,
  quotaHistory,
  scope = $bindable(""),
  window = $bindable("24h"),
  tab: initialtab,
  ontab,
  initialdispatches,
  initialinspections,
  inspectionsunavailable,
  busy = false,
  refresh,
  openagent,
  opengroup,
  openchannels,
  openharnesses,
  opentemplates,
}: {
  store?: Store;
  data: Snapshot;
  dashboard: Dashboard;
  quotaSnapshot?: Quotasnapshot;
  quotaHistory?: Quotasnapshot[];
  scope?: string;
  window?: Dashboardwindow;
  tab?: Dashtab;
  ontab?: (next: Dashtab) => void;
  initialdispatches?: Dispatch[];
  initialinspections?: Groupinspection[];
  inspectionsunavailable?: boolean;
  busy?: boolean;
  refresh: (groupid?: string, window?: Dashboardwindow) => void;
  openagent?: (groupid: string, agentid: string) => void;
  opengroup?: (id: string) => void;
  openchannels?: () => void;
  openharnesses?: () => void;
  opentemplates?: () => void;
} = $props();

let scopes = $derived([
  { value: "", label: "All groups" },
  ...data.groups.map((row) => ({ value: row.id, label: row.title })),
]);

let picked = $state<Dashtab | null>(null);
let activetab = $derived<Dashtab>(
  ontab
    ? (initialtab ?? parsedashtab(data.preferences?.dashboard_tab) ?? readdashtab())
    : (picked ?? initialtab ?? parsedashtab(data.preferences?.dashboard_tab) ?? readdashtab()),
);
let opscount = $derived(livetasks(data.tasks, data.groups).filter((row) => !scope || row.group.id === scope).length);
let taboptions = $derived([
  { value: "overview", label: "Overview" },
  { value: "telemetry", label: "Telemetry" },
  { value: "operations", label: "Operations", count: opscount || undefined },
  { value: "governance", label: "Governance" },
]);

telemetryscope(() => ({ surface: "dashboard", group_id: scope || null }));

function pickscope(next: string) {
  scope = next;
  refresh(next || undefined, window);
}

function pickwindow(next: Dashboardwindow) {
  refresh(scope || undefined, next);
}

function selecttab(next: string) {
  const valid = parsedashtab(next) ?? "overview";
  picked = valid;
  writedashtab(valid);
  void store?.updatePreferences({ dashboard_tab: valid });
  ontab?.(valid);
}
</script>

{#snippet head()}
  <Stack gap="0.45rem">
    <Line flow="fold" justify="space-between" gap="0.6rem">
      <Stack gap="0.2rem">
        <Text kind="title">Dashboard</Text>
        <Text kind="muted">Fleet health, deduplicated token usage, efficiency and delivery quality.</Text>
      </Stack>
      <Line flow="fold" gap="0.5rem">
        <Windowpick bind:value={window} change={pickwindow} />
        <Pick inline label="Scope" options={scopes} bind:value={() => scope, pickscope} />
        <Button size="sm" icon="refresh" label="Refresh" {busy} onclick={() => refresh(scope || undefined, window)} />
      </Line>
    </Line>
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Segment label="Dashboard tabs" mode="tabs" options={taboptions} bind:value={() => activetab, selecttab} />
    </Line>
  </Stack>
{/snippet}

<Pane label="Dashboard" skin="ground" {head}>
  {#if activetab === "telemetry"}
    <Telemetry {dashboard} {scope} {window} {opengroup} {openagent} {quotaSnapshot} {quotaHistory} />
  {:else if activetab === "operations"}
    <Operations
      {store}
      {data}
      {dashboard}
      {scope}
      {openagent}
      {opengroup}
      {initialdispatches}
      {initialinspections}
      {inspectionsunavailable}
    />
  {:else if activetab === "governance"}
    <Governance {store} {data} {dashboard} {opengroup} {openharnesses} {opentemplates} />
  {:else}
    <Overview {store} {data} {dashboard} {window} {opengroup} {openagent} {openchannels} opentab={selecttab} />
  {/if}
</Pane>
