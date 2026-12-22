<script lang="ts">
import {
  Button,
  Card,
  Grid,
  Line,
  Menu,
  Pane,
  Rule,
  Segment,
  Stack,
  Tag,
  Text,
  telemetryscope,
} from "@workshop/components";
import type { Dashboard, Dashboardwindow, Groupstatus, Item, Snapshot } from "@workshop/client";
import { demodashboard } from "../lib/fixture";
import { active, groupretired, percent, tagsign, tokens, tone } from "../lib/format";
import { loadproject } from "../lib/project";
import type { Drill, Panel } from "../lib/store";
import Activity from "./group/sub/Activity.svelte";
import Bylawspanel from "./group/sub/Bylawspanel.svelte";
import Labels from "./group/sub/Labels.svelte";
import Parentlink from "./group/sub/Parentlink.svelte";
import Subgroups from "./group/sub/Subgroups.svelte";
import Hintmenu from "./group/Hintmenu.svelte";
import Retirebanner from "./group/Retirebanner.svelte";
import Retiregroup from "./group/Retiregroup.svelte";
import { bylawsset, labeltone } from "../window/charter";
import { key, recall, remember } from "../window/swr";

let {
  store,
  detail,
  data,
  inspector,
  retired = $bindable(false),
  bylaws = $bindable(false),
  toggle,
  inspect,
  openagent,
  opentelemetry,
  add,
  newgroup,
  navigate,
  mode,
}: Panel & {
  data?: Snapshot;
  inspector: boolean;
  retired?: boolean;
  bylaws?: boolean;
  toggle: () => void;
  inspect: (target: Drill) => void;
  openagent: (agentid: string) => void;
  opentelemetry?: (groupid: string) => void;
  add: () => void;
  newgroup?: (parent?: string) => void;
  navigate?: (id: string) => void;
  mode?: (next: "group" | "project" | "board") => void;
} = $props();

const statuses: Groupstatus[] = ["active", "paused", "completed", "archived"];
const alertstates = new Set(["failed", "limited", "auth"]);
const range: Dashboardwindow = "all";
let snap = $derived(data ?? store.data);
telemetryscope(() => ({ surface: "group", group_id: detail.group.id }));
let livemetrics = $state.raw<Dashboard | null>(null);
let owner = "";
let metrics = $derived(livemetrics ?? demodashboard(snap, detail.group.id));

$effect(() => {
  const target = detail.group.id;
  store.select(target);
  if (!store.api) {
    livemetrics = null;
    owner = "";
    return;
  }
  const slot = key(target, range);
  if (owner !== slot) {
    livemetrics = recall(target, range);
    owner = slot;
  }
  let live = true;
  void store.loadposts(target);
  void loadproject(store, target);
  void store
    .metrics(target, range)
    .then((next) => {
      remember(target, range, next);
      if (live) livemetrics = next;
    })
    .catch(() => {});
  return () => {
    live = false;
  };
});

let activeagents = $derived(detail.agents.filter((row) => !row.retired_at));
let retiredagents = $derived(detail.agents.filter((row) => !!row.retired_at));
let streaming = $derived(activeagents.filter((row) => active(row.turn_state)).length);
let activecheckouts = $derived(
  detail.checkouts.filter((row) => row.state === "active" || row.state === "verified").length,
);
let activeitems = $derived(detail.items.filter((row) => row.lane === "in_progress" || row.lane === "in_review"));
let doneitems = $derived(detail.items.filter((row) => row.lane === "done").length);
function verifiedready(item: Item) {
  return item.lane !== "done" && !item.integration && Boolean(item.verifications.at(-1)?.passed);
}
let erroragents = $derived(activeagents.filter((row) => alertstates.has(row.turn_state)));
let urgenttasks = $derived(
  detail.tasks.filter(
    (row) =>
      row.status === "submitted" ||
      row.status === "rejected" ||
      (row.kind === "decide" && row.status !== "settled" && row.status !== "cancelled"),
  ),
);
let operatorposts = $derived(
  detail.posts.filter((row) => row.mentions.some((name) => name.toLowerCase() === "operator")).slice(-3),
);
let readyitems = $derived(detail.items.filter(verifiedready));
let timeouts = $derived(metrics.fleet.inbox_timeouts ?? 0);
let stalled = $derived(metrics.fleet.stalled_turns ?? []);
let friction = $derived((timeouts > 0 ? 1 : 0) + stalled.length);
let attention = $derived(erroragents.length + readyitems.length + operatorposts.length + urgenttasks.length + friction);
let attentionnote = $derived(
  attention
    ? `${urgenttasks.length} tasks · ${readyitems.length} ready · ${erroragents.length} errors` +
        (friction ? ` · ${friction} friction` : "")
    : "Clear · no pending attention",
);
let grouplabels = $derived(detail.group.labels ?? []);
let statusitems = $derived(
  statuses.map((next) => ({
    label: next[0].toUpperCase() + next.slice(1),
    selected: detail.group.status === next,
    onclick: () => store.patch(detail.group, next),
  })),
);
let retiring = $state(false);
let locked = $derived(groupretired(detail.group));
let parentgroup = $derived(
  detail.group.parent_group_id ? snap.groups.find((row) => row.id === detail.group.parent_group_id) : undefined,
);
let children = $derived(snap.groups.filter((row) => row.parent_group_id === detail.group.id));
let secretaryset = $derived(snap.secretary?.group_id === detail.group.id);
const togglesecretary = () => void store.setsecretary(secretaryset ? null : detail.group.id);
let moreitems = $derived([
  ...(!locked && !detail.group.parent_group_id
    ? [
        { label: "New Sub-Group", icon: "plus" as const, onclick: () => newgroup?.(detail.group.id) },
        { label: secretaryset ? "Unset Secretary" : "Set as Secretary", onclick: togglesecretary },
      ]
    : []),
  ...(!locked
    ? [{ label: "Retire Group", icon: "archive" as const, danger: true, onclick: () => (retiring = true) }]
    : []),
]);
</script>

{#snippet headactions()}
  <Line flow="fold" gap="0.35rem">
    <Segment
      label="Group surface"
      mode="tabs"
      options={[
        { value: "group", label: "Overview" },
        { value: "project", label: "Project", count: detail.items.length || undefined },
        { value: "board", label: "Board", count: detail.posts.length || undefined },
      ]}
      bind:value={() => "group", (next) => mode?.(next as "group" | "project" | "board")}
    />
    <Button
      size="sm"
      kind="ghost"
      icon="sliders"
      label="Telemetry ↗"
      onclick={() => opentelemetry?.(detail.group.id)}
    />
    {#if !locked}
      <Button size="sm" kind="ghost" icon="plus" label="Spawn" onclick={add} />
    {/if}
    <Button
      size="sm"
      kind={inspector ? "secondary" : "ghost"}
      icon="panel"
      label={inspector ? "Hide" : "Inspect"}
      onclick={toggle}
    />
    {#if moreitems.length}
      <Menu label="More" size="sm" kind="ghost" align="end" items={moreitems} />
    {/if}
  </Line>
{/snippet}

{#snippet grouplabel(item: string)}
  {@const icon = tagsign(item)}
  {#if icon}
    <Tag tone={labeltone(item)} {icon} title={item} />
  {:else}
    <Tag tone={labeltone(item)}>{item}</Tag>
  {/if}
{/snippet}

{#snippet statuscontrols()}
  <Tag tone={locked ? "warn" : tone(detail.group.status)} dot>{locked ? "retired" : detail.group.status}</Tag>
  {#each grouplabels as item (item)}
    {@render grouplabel(item)}
  {/each}
  {#if !locked}
    <Menu label="Status" size="sm" kind="ghost" items={statusitems} />
    <Hintmenu group={detail.group} {store} />
  {/if}
{/snippet}

{#snippet head()}
  <Stack gap="0.3rem">
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Line flow="fold" gap="0.45rem">
        <Text kind="heading" as="h2">{detail.group.title}</Text>
        {@render statuscontrols()}
      </Line>
      {@render headactions()}
    </Line>
    <Text kind="muted">{detail.group.scope ?? detail.group.goal ?? "No group scope or bylaws recorded."}</Text>
  </Stack>
{/snippet}

{#snippet vitals()}
  <Grid columns={4} gap="0.75rem">
    <Card compact mark={attention ? "warn" : "ok"}>
      <Text kind="label">Attention</Text>
      <Text kind="metric">{attention}</Text>
      <Text kind="muted">{attentionnote}</Text>
    </Card>
    <Card compact mark={readyitems.length ? "warn" : activeitems.length ? "accent" : "ok"}>
      <Text kind="label">Delivery</Text>
      <Text kind="metric">{doneitems} / {detail.items.length}</Text>
      <Text kind="muted">{activeitems.length} in flight · {activecheckouts} checkouts</Text>
    </Card>
    <Card compact mark={erroragents.length ? "danger" : streaming ? "ok" : "neutral"}>
      <Text kind="label">Crew</Text>
      <Text kind="metric">{activeagents.length}</Text>
      <Text kind="muted">{streaming} live · {retiredagents.length} retired</Text>
    </Card>
    <Card compact mark="accent">
      <Line flow="fold" justify="space-between" gap="0.3rem">
        <Text kind="label">Group Usage</Text>
        <Button size="sm" kind="ghost" label="Telemetry ↗" onclick={() => opentelemetry?.(detail.group.id)} />
      </Line>
      <Text kind="metric">{tokens(metrics.usage.total.total)}</Text>
      <Text kind="muted">{percent(metrics.usage.cache_hit_rate)} cache · {metrics.usage.turns} turns</Text>
    </Card>
  </Grid>
{/snippet}

{#snippet bylawstoggle()}
  <Button size="sm" kind="ghost" label={bylaws ? "Hide Bylaws" : "Show Bylaws"} onclick={() => (bylaws = !bylaws)} />
{/snippet}

{#snippet bylawsmeta()}
  <Line flow="fold" gap="0.4rem">
    <Tag tone={bylawsset(detail.group) ? "accent" : "neutral"}>rev {detail.group.bylaws_rev ?? 0}</Tag>
    <Text kind={detail.group.scope ? "body" : "muted"}>
      {detail.group.scope || "No scope configured"}
    </Text>
  </Line>
{/snippet}

{#snippet bylawssection()}
  <Rule label="Group Scope & Bylaws" action={bylawstoggle} />
  {#if bylaws}
    <Bylawspanel {store} {detail} {snap} />
  {:else}
    <Card compact>
      <Line flow="fold" justify="space-between" gap="0.5rem">
        {@render bylawsmeta()}
        <Button size="sm" kind="ghost" label="Expand" onclick={() => (bylaws = true)} />
      </Line>
    </Card>
  {/if}
{/snippet}

<Pane label="Group Overview" skin="ground" {head}>
  <Stack gap="1.1rem">
    <Retirebanner group={detail.group} />
    {#if parentgroup}
      <Parentlink group={parentgroup} open={() => navigate?.(parentgroup.id)} />
    {/if}
    {#if !detail.group.parent_group_id && children.length}
      <Subgroups data={snap} group={detail.group} open={(id) => (id ? navigate?.(id) : newgroup?.(detail.group.id))} />
    {/if}
    {@render vitals()}
    <Activity
      {store}
      {detail}
      {snap}
      bind:retired
      {erroragents}
      {urgenttasks}
      {operatorposts}
      {readyitems}
      {timeouts}
      {stalled}
      {attention}
      {inspect}
      {openagent}
      {add}
      {mode}
    />
    <Labels {store} group={detail.group} />
    {@render bylawssection()}
  </Stack>
</Pane>
{#if !locked}
  <Retiregroup group={detail.group} {store} bind:open={retiring} />
{/if}
