<script lang="ts">
import {
  Pane,
  Search,
  Text,
  Stack,
  Rule,
  Button,
  Tree,
  Menu,
  telemetryscope,
  type Treenode,
} from "@workshop/components";
import {
  active as running,
  groupretired,
  harnessicon,
  isleader,
  liveness,
  pulse,
  tagsign,
  tone,
  usertags,
} from "../format";
import type { Agent, Group, Snapshot } from "@workshop/client";
import { filter, view } from "../store";

let {
  data,
  surface = "group",
  active,
  agent,
  busy = false,
  create,
  select,
  inspect,
  reorder,
}: {
  data: Snapshot;
  surface?: string;
  active?: string;
  agent?: string;
  busy?: boolean;
  create: (parent?: string) => void;
  select: (id: string) => void;
  inspect: (groupid: string, agentid: string) => void;
  reorder?: (ids: string[]) => void;
} = $props();

let query = $state("");
let retiredopen = $state(false);
telemetryscope(() => ({ surface: "rail", group_id: active ?? null }));

function agentnode(
  row: Group,
  item: Agent,
  inagent: boolean,
  globalmins: number,
  retired: boolean,
  finished = false,
): Treenode {
  const lead = isleader(item);
  const tags = usertags(item.tags);
  const domain = tags.find((tag) => tag.toLowerCase().startsWith("domain:") && tagsign(tag));
  const known = domain ?? tags.find((tag) => tagsign(tag));
  const signal = (known ? tagsign(known) : null) ?? (lead ? "leader" : "worker");
  const meta = tags.find((tag) => !tagsign(tag));
  const info = lead && !retired ? liveness(row, item, undefined, globalmins) : undefined;
  const detail = [item.name, lead ? "leader" : "worker", item.harness, item.turn_state, ...tags]
    .filter(Boolean)
    .join(" · ");
  return {
    id: "agent:" + row.id + ":" + item.id,
    label: item.name,
    meta,
    signal,
    icon: harnessicon(item.harness),
    dot: true,
    tone: finished ? "neutral" : info ? info.tone : tone(item.turn_state),
    pulse: finished ? false : info ? info.pulse : pulse(item.turn_state),
    muted: finished,
    badge: finished ? "finished" : undefined,
    badgetone: finished ? "neutral" : undefined,
    title: info ? detail + " · " + info.title : detail,
    active: inagent && agent === item.id,
    onclick: () => inspect(row.id, item.id),
  };
}

function finishedgroup(row: Group, count: number, children: Treenode[]): Treenode {
  return { id: "finished:" + row.id, label: "Finished (" + count + ")", expanded: false, children };
}

function groupnode(row: Group, nested = false, matchedids = new Set<string>()): Treenode {
  const detail = view(data, row);
  const agents = detail.agents.filter((item) => !item.retired_at);
  const finished = agents.filter((item) => {
    const tags = item.tags ?? [];
    const tasks = detail.tasks.filter((task) => task.assignee_agent_id === item.id);
    return (
      !isleader(item) &&
      !running(item.turn_state) &&
      !tags.some((tag) => tag.startsWith("secretary:") || tag === "persistent" || tag === "standing") &&
      tasks.length > 0 &&
      tasks.every((task) => task.status === "settled" || task.status === "cancelled")
    );
  });
  const working = agents.filter((item) => !finished.some((done) => done.id === item.id));
  const ingroup = (surface === "group" || surface === "project" || surface === "board") && active === row.id;
  const inagent = surface === "agent" && active === row.id;
  const retired = groupretired(row);
  const parent = row.parent_group_id ? data.groups.find((item) => item.id === row.parent_group_id) : undefined;
  const globalmins = data.hint?.interval_mins ?? 30;
  const leader = agents.find(isleader);
  const childgroups = data.groups.filter((item) => item.parent_group_id === row.id && !groupretired(item));
  const childagents = childgroups.flatMap((item) => view(data, item).agents.filter((agent) => !agent.retired_at));
  const info = retired ? undefined : liveness(row, leader, [...agents, ...childagents], globalmins);
  const children = working.length
    ? working.map((item) => agentnode(row, item, inagent, globalmins, retired))
    : undefined;
  const finishednodes = finished.map((item) => agentnode(row, item, inagent, globalmins, retired, true));
  const settled = finished.length >= 2 ? [finishedgroup(row, finished.length, finishednodes)] : finishednodes;
  const allchildren = [...(children ?? []), ...settled];
  const visiblechildren = childgroups
    .filter((item) => !searching || matchedids.has(item.id))
    .map((item) => groupnode(item, true, matchedids));
  const merged = [...allchildren, ...visiblechildren];
  const count = agents.length + (agents.length === 1 ? " agent" : " agents");
  const livecount = working.filter((item) => running(item.turn_state)).length;
  const summary = agents.length
    ? count +
      (livecount ? " · " + livecount + " live" : "") +
      (finished.length ? " · " + finished.length + " finished" : "")
    : undefined;
  const groupsub = nested ? "sub-group" + (summary ? " · " + summary : "") : summary;
  const labels = row.labels ?? [];
  const labelicon = labels.map(tagsign).find((icon) => icon !== null) ?? undefined;
  const issec = row.id === secretaryid;
  return {
    id: "group:" + row.id,
    label: row.title,
    sub: retired && parent ? "under " + parent.title : groupsub,
    icon: retired ? undefined : issec ? "secretary" : labelicon,
    badge: retired ? "retired" : info?.badge,
    badgetone: retired ? "neutral" : info?.badgetone,
    muted: retired,
    dot: retired ? false : (info?.dot ?? false),
    signal: retired ? undefined : info?.signal,
    solid: retired ? false : info?.solid,
    tone: retired ? "neutral" : (info?.tone ?? "neutral"),
    pulse: retired ? false : (info?.pulse ?? false),
    title: retired
      ? undefined
      : [row.title, issec ? "secretary" : undefined, ...labels, groupsub, info?.title].filter(Boolean).join(" · "),
    active: ingroup,
    expanded: retired
      ? ingroup || inagent
      : row.status === "active" ||
        ingroup ||
        inagent ||
        Boolean(query.trim()) ||
        childgroups.some((item) => item.id === active),
    onclick: () => select(row.id),
    children: merged.length ? merged : undefined,
  };
}

let searching = $derived(Boolean(query.trim()));
let matched = $derived(filter(data, query));
let matchedids = $derived(new Set(matched.map((row) => row.id)));
let topactive = $derived(
  matched.filter(
    (row) =>
      !groupretired(row) &&
      (!row.parent_group_id ||
        !data.groups.some((parent) => parent.id === row.parent_group_id && !groupretired(parent))),
  ),
);
let retiredgroups = $derived(searching ? matched.filter(groupretired) : data.groups.filter(groupretired));
let retirednodes = $derived(retiredgroups.map((row) => groupnode(row, false, matchedids)));
let showretired = $derived(retiredopen || searching);
let secretaryid = $derived(data.secretary?.group_id);
let selectedl1 = $derived(data.groups.find((row) => row.id === active && !row.parent_group_id && !groupretired(row)));
let groupitems = $derived([
  { label: "New Group", icon: "plus" as const, onclick: () => create() },
  ...(selectedl1 ? [{ label: "New Sub-Group", icon: "plus" as const, onclick: () => create(selectedl1.id) }] : []),
]);
let orderedtop = $derived.by(() => {
  const rows = [...topactive];
  const index = rows.findIndex((row) => row.id === secretaryid);
  if (index > 0) rows.unshift(...rows.splice(index, 1));
  return rows;
});
let activenodes = $derived(orderedtop.map((row) => groupnode(row, false, matchedids)));

function handleorder(ids: string[]) {
  const top = new Set(topactive.map((row) => row.id));
  reorder?.(ids.map((id) => id.replace(/^group:/, "")).filter((id) => top.has(id)));
}
</script>

{#snippet addgroup()}
  <Menu
    label="Actions"
    size="sm"
    kind="ghost"
    icon="plus"
    align="end"
    items={groupitems.map((item) => ({ ...item, disabled: busy }))}
  />
{/snippet}

{#snippet toggleretired()}
  <Button size="sm" kind="ghost" label={showretired ? "Hide" : "Show"} onclick={() => (retiredopen = !retiredopen)} />
{/snippet}

{#snippet head()}
  <Stack gap="0.6rem">
    <Rule label="Groups" action={addgroup} />
    <Search label="Filter groups" placeholder="status:active tag:… -paused" bind:value={query} />
  </Stack>
{/snippet}

{#snippet retiredsection()}
  <Stack gap="0.45rem">
    <Rule label={"Retired Groups (" + retirednodes.length + ")"} action={searching ? undefined : toggleretired} />
    {#if showretired}
      <Tree label="Retired Groups" items={retirednodes} />
    {/if}
  </Stack>
{/snippet}

<Pane label="Navigation" skin="panel" {head}>
  <Stack gap="0.75rem">
    {#if activenodes.length}
      <Tree
        label="Groups"
        items={activenodes}
        draggable={!searching && activenodes.length > 1 && Boolean(reorder)}
        onreorder={handleorder}
      />
    {:else if !(searching && retirednodes.length)}
      <Text kind="muted">No matching groups</Text>
    {/if}
    {#if retirednodes.length}
      {@render retiredsection()}
    {/if}
  </Stack>
</Pane>
