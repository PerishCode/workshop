<script lang="ts" module>
import type { Quotasnapshot as Snapshot } from "@workshop/client";

export type Dockpane = "decisions" | "status" | null;

export function settle(current: Snapshot, next: Snapshot): Snapshot {
  return next.providers.length || !current.providers.length ? next : current;
}

export function again(api: boolean, next: Snapshot, count: number): boolean {
  return api && next.refreshing && !next.providers.length && count < 5;
}

export function nextpane(current: Dockpane, target: "decisions" | "status", pending: number): Dockpane {
  if (target === "decisions" && pending === 0) return null;
  return current === target ? null : target;
}
</script>

<script lang="ts">
import { untrack } from "svelte";
import { Button, Dock, Grid, Text, telemetryscope } from "@workshop/components";
import type { Group, Interaction, Provider, Quotasnapshot, Snapshot as Statesnap, Task } from "@workshop/client";
import { active } from "../lib/format";
import type { Store, view } from "../lib/store";
import { countdown, inflight, pendingdecisions, pills, settledprogress, working } from "./helpers";
import Interactpane from "./Interactpane.svelte";
import Progresspane from "./Progresspane.svelte";
import Quotapane from "./Quotapane.svelte";

const poll = 180000;
const none: Quotasnapshot = { providers: [], refreshing: false };

let {
  store,
  detail,
  data,
  openagent,
  opengroup,
  oncontinue,
  onmaterial,
  interactions,
  groups,
  tasks: tasklist,
  providers,
  open = $bindable(false),
  pane = $bindable<Dockpane>(null),
}: {
  store: Store;
  detail?: ReturnType<typeof view>;
  data?: Statesnap;
  openagent?: (groupid: string, agentid: string) => void;
  opengroup?: (groupid: string) => void;
  oncontinue?: (groupid: string, agentid: string) => void;
  onmaterial?: (materialid: string, interactionid: string) => void;
  interactions?: Interaction[];
  groups?: Group[];
  tasks?: Task[];
  providers?: Provider[];
  open?: boolean;
  pane?: Dockpane;
} = $props();

telemetryscope(() => ({ surface: "dock", group_id: detail?.group.id ?? null }));

let quota = $state.raw<Quotasnapshot>(none);
let refreshing = $state(false);
let now = $state(Date.now());

let allinteractions = $derived(interactions ?? data?.interactions ?? []);
let allgroups = $derived(groups ?? data?.groups ?? []);
let alltasks = $derived(tasklist ?? data?.tasks ?? store.data.tasks);
let decisions = $derived(pendingdecisions(allinteractions));
let critical = $derived(decisions.some((row) => row.priority === "critical"));
let soonest = $derived.by(() => {
  const next = [...decisions].sort((a, b) => Date.parse(a.expires_at) - Date.parse(b.expires_at))[0];
  return next ? countdown(next.expires_at, now, next.on_timeout).split(" · ")[0] : "";
});
let decisionlabel = $derived(decisions.length + (decisions.length > 1 ? " decisions · " : " decision · ") + soonest);

let tasks = $derived((detail?.tasks ?? []).filter(inflight));
let streaming = $derived(
  (detail?.agents ?? []).some((row) => !row.retired_at && !!row.active_lease && active(row.turn_state)),
);
let pulsing = $derived(streaming || working(tasks));
let percent = $derived(settledprogress(tasks));
let summary = $derived.by(() => {
  const title = detail?.group.title ?? "Workshop";
  if (!tasks.length) return title + " · Idle";
  return title + " · " + tasks.length + " active" + (percent === null ? "" : " · " + percent + "%");
});
let badges = $derived(pills(quota));
let external = $derived(providers ?? data?.providers ?? store.data.providers);
let shown = $derived<Dockpane>(open ? (pane ?? (decisions.length ? "decisions" : "status")) : null);

function togglepane(target: "decisions" | "status") {
  const next = nextpane(shown, target, decisions.length);
  pane = next;
  open = next !== null;
}

function closepane() {
  pane = null;
  open = false;
}

function jumpgroup(groupid: string) {
  opengroup?.(groupid);
  closepane();
}

function jumpcontinue(groupid: string, agentid: string) {
  if (oncontinue) oncontinue(groupid, agentid);
  else openagent?.(groupid, agentid);
  closepane();
}

$effect(() => {
  if (shown === "decisions" && decisions.length === 0) {
    pane = null;
    open = false;
  }
});

$effect(() => {
  if (!decisions.length) return;
  now = Date.now();
  const timer = setInterval(() => (now = Date.now()), 1000);
  return () => clearInterval(timer);
});

function adopt(next: Quotasnapshot) {
  quota = settle(
    untrack(() => quota),
    next,
  );
}

async function refresh() {
  refreshing = true;
  adopt(await store.quota(true));
  refreshing = false;
}

$effect(() => {
  const target = store;
  const api = Boolean(target.api);
  let live = true;
  let count = 0;
  let retry: ReturnType<typeof setTimeout> | undefined;
  quota = none;
  const pull = async () => {
    const next = await target.quota();
    if (!live) return;
    adopt(next);
    if (again(api, next, count)) {
      count += 1;
      retry = setTimeout(pull, 2000);
    } else {
      count = 0;
    }
  };
  void pull();
  const timer = api ? setInterval(pull, poll) : undefined;
  return () => {
    live = false;
    clearTimeout(retry);
    clearInterval(timer);
  };
});
</script>

{#snippet left()}
  <Button
    size="sm"
    pill
    icon={pulsing ? "running" : "idle"}
    tone={pulsing ? "accent" : "neutral"}
    dot={pulsing || tasks.length > 0}
    pulse={pulsing}
    expanded={shown === "status"}
    label={summary}
    track="dock-status"
    onclick={() => togglepane("status")}
  />
  {#if decisions.length}
    <Button
      size="sm"
      pill
      icon="decision"
      tone={critical ? "danger" : "warn"}
      dot
      pulse
      expanded={shown === "decisions"}
      label={decisionlabel}
      track="dock-decisions"
      onclick={() => togglepane("decisions")}
    />
  {/if}
{/snippet}

{#snippet right()}
  {#each badges as pill (pill.id)}
    <Button
      size="sm"
      pill
      icon={pill.icon}
      tone={pill.tone}
      expanded={shown === "status"}
      aria={pill.aria}
      label={pill.label + " " + pill.pct + "%"}
      track={"dock-quota-" + pill.provider}
      onclick={() => togglepane("status")}
    />
  {/each}
{/snippet}

<Dock bind:open toggle={false} onclose={closepane} label="Progress and quota" {left} {right}>
  {#if shown === "decisions"}
    <Interactpane
      {store}
      items={decisions}
      groups={allgroups}
      tasks={alltasks}
      {now}
      opengroup={opengroup ? jumpgroup : undefined}
      oncontinue={oncontinue || openagent ? jumpcontinue : undefined}
      {onmaterial}
    />
  {:else if shown === "status"}
    <Grid columns={2}>
      {#if detail}
        <Progresspane {detail} {openagent} />
      {:else}
        <Text kind="muted">No focused group.</Text>
      {/if}
      <Quotapane {quota} {refreshing} {refresh} providers={external} testprovider={(id) => store.testprovider(id)} />
    </Grid>
  {/if}
</Dock>
