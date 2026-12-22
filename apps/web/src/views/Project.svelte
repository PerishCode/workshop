<script lang="ts">
import {
  Button,
  Card,
  Empty,
  Grid,
  Icon,
  Line,
  Menu,
  Pane,
  Pick,
  Rule,
  Search,
  Segment,
  Stack,
  Tag,
  Text,
  telemetryscope,
} from "@workshop/components";
import type { Groupstatus, Item, Itemlane, Projectrepo } from "@workshop/client";
import { path as formatpath, groupretired, tagsign, tone } from "../lib/format";
import { labeltone } from "../window/charter";
import { blankproject, labels, lanes, loadproject, removeitem, removerepo, updateitem } from "../lib/project";
import type { Panel } from "../lib/store";
import Hintmenu from "./group/Hintmenu.svelte";
import Retirebanner from "./group/Retirebanner.svelte";
import Retiregroup from "./group/Retiregroup.svelte";
import Itemcard from "./project/Itemcard.svelte";
import Modals, { type Dialog } from "./project/Modals.svelte";

let {
  store,
  detail,
  inspector,
  toggle,
  add,
  mode,
}: Panel & {
  inspector: boolean;
  toggle: () => void;
  add: () => void;
  mode?: (next: "group" | "project" | "board") => void;
} = $props();

const statuses: Groupstatus[] = ["active", "paused", "completed", "archived"];

let lanefilter = $state("all");
let repofilter = $state("");
let query = $state("");
let dialog = $state<Dialog | null>(null);

let id = $derived(detail.group.id);
telemetryscope(() => ({ surface: "project", group_id: detail.group.id }));
let project = $derived(detail.project ?? blankproject(detail.group));
let checkoutmap = $derived(new Map(detail.checkouts.map((row) => [row.id, row])));

$effect(() => {
  const target = id;
  store.select(target);
  if (store.api) void loadproject(store, target);
});

let statusitems = $derived(
  statuses.map((next) => ({
    label: next[0].toUpperCase() + next.slice(1),
    selected: detail.group.status === next,
    onclick: () => store.patch(detail.group, next),
  })),
);

let repooptions = $derived([
  { value: "", label: "All repositories" },
  ...project.repos.map((row) => ({ value: row.repo_root, label: row.alias + " (" + row.default_branch + ")" })),
]);

let filtered = $derived.by(() => {
  const needle = query.trim().toLowerCase();
  return detail.items.filter((item) => {
    if (repofilter && item.repo_root !== repofilter) return false;
    if (!needle) return true;
    const text = [item.key, item.title, item.summary, item.wave ?? "", item.external_ref ?? "", item.repo_root ?? ""]
      .join(" ")
      .toLowerCase();
    return text.includes(needle);
  });
});

let laneoptions = $derived([
  { value: "all", label: "All", count: filtered.length },
  ...lanes.map((value) => ({
    value,
    label: labels[value],
    count: filtered.filter((row) => row.lane === value).length,
  })),
]);

let visiblelanes = $derived(lanefilter === "all" ? lanes : lanes.filter((value) => value === lanefilter));

function itemsfor(lane: Itemlane) {
  return filtered.filter((row) => row.lane === lane);
}

function move(item: Item, lane: Itemlane) {
  if (item.lane === lane) return;
  void updateitem(store, item, { lane }, "Moved to " + labels[lane]);
}

function remove(item: Item) {
  void removeitem(store, item);
}

let retiring = $state(false);
let locked = $derived(groupretired(detail.group));
let grouplabels = $derived(detail.group.labels ?? []);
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
      bind:value={() => "project", (next) => mode?.(next as "group" | "project" | "board")}
    />
    {#if !locked}
      <Button size="sm" kind="primary" icon="plus" label="New Item" onclick={() => (dialog = { kind: "item" })} />
      <Button size="sm" kind="ghost" icon="plus" label="Spawn" onclick={add} />
    {/if}
    <Button
      size="sm"
      kind={inspector ? "secondary" : "ghost"}
      icon="panel"
      label={inspector ? "Hide" : "Inspect"}
      onclick={toggle}
    />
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
    <Button size="sm" kind="ghost" icon="archive" label="Retire Group" onclick={() => (retiring = true)} />
  {/if}
{/snippet}

{#snippet head()}
  <Stack gap="0.25rem">
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Line flow="fold" gap="0.45rem">
        <Text kind="heading" as="h2">{detail.group.title}</Text>
        {@render statuscontrols()}
      </Line>
      {@render headactions()}
    </Line>
    {#if detail.group.goal}
      <Text kind="muted">{detail.group.goal}</Text>
    {/if}
  </Stack>
{/snippet}

{#snippet repohead()}
  <Stack gap="0.2rem">
    <Line flow="fold" gap="0.4rem">
      <Text kind="heading" as="h3">{project.title}</Text>
      <Tag>{project.repos.length} {project.repos.length === 1 ? "repo" : "repos"}</Tag>
    </Line>
    {#if project.summary}
      <Text kind="muted">{project.summary}</Text>
    {/if}
  </Stack>
{/snippet}

{#snippet repobuttons()}
  <Line flow="fold" gap="0.35rem">
    {#if store.api}
      <Button size="sm" kind="ghost" icon="refresh" label="Refresh" onclick={() => loadproject(store, id, true)} />
    {/if}
    {#if !locked}
      <Button size="sm" kind="ghost" label="Edit Project" onclick={() => (dialog = { kind: "project" })} />
      <Button size="sm" icon="plus" label="Add Repo" onclick={() => (dialog = { kind: "repo" })} />
    {/if}
  </Line>
{/snippet}

{#snippet repochip(entry: Projectrepo)}
  <Line gap="0.2rem">
    <Button
      size="sm"
      kind={repofilter === entry.repo_root ? "secondary" : "ghost"}
      icon="branch"
      label={entry.alias + " · " + entry.default_branch}
      onclick={() => (repofilter = repofilter === entry.repo_root ? "" : entry.repo_root)}
    />
    <Text kind="mono">{formatpath(entry.repo_root)}</Text>
    {#if !locked}
      <Button
        size="sm"
        kind="ghost"
        icon="close"
        aria={"Remove " + entry.alias}
        onclick={() => removerepo(store, project, entry.repo_root)}
      />
    {/if}
  </Line>
{/snippet}

{#snippet repobar()}
  <Card>
    <Line flow="fold" justify="space-between" gap="0.5rem">
      {@render repohead()}
      {@render repobuttons()}
    </Line>
    <Line flow="fold" gap="0.4rem">
      {#each project.repos as entry (entry.repo_root)}
        {@render repochip(entry)}
      {:else}
        <Text kind="muted">No repositories tracked yet. Add one or more repositories for this group.</Text>
      {/each}
    </Line>
  </Card>
{/snippet}

{#snippet filters()}
  <Line flow="fold" justify="space-between" gap="0.6rem">
    <Segment label="Lane filter" mode="tabs" options={laneoptions} bind:value={lanefilter} />
    <Line flow="fold" gap="0.45rem">
      {#if project.repos.length > 1}
        <Pick label="Repository" options={repooptions} bind:value={repofilter} />
      {/if}
      <Search label="Filter items" placeholder="P-1, wave, ref, title…" bind:value={query} />
    </Line>
  </Line>
{/snippet}

{#snippet lanegrid(cards: Item[])}
  <Grid columns="auto">
    {#each cards as item (item.id)}
      <Itemcard
        {item}
        {project}
        {detail}
        checkout={item.checkout_id ? checkoutmap.get(item.checkout_id) : undefined}
        {move}
        edit={(target) => (dialog = { kind: "item", item: target })}
        open={(target) => (dialog = { kind: "checkout", item: target })}
        finish={(target, checkout) => (dialog = { kind: "finish", item: target, checkout })}
        verify={(target) => (dialog = { kind: "verify", item: target })}
        integrate={(target) => (dialog = { kind: "integrate", item: target })}
        {remove}
      />
    {/each}
  </Grid>
{/snippet}

{#snippet lanegroup(lane: Itemlane, cards: Item[])}
  {#snippet addlane()}
    <Button size="sm" kind="ghost" icon="plus" label="Add" onclick={() => (dialog = { kind: "item", lane })} />
  {/snippet}
  <Stack gap="0.5rem">
    <Rule label={labels[lane] + " · " + cards.length} action={locked ? undefined : addlane} />
    {#if cards.length}
      {@render lanegrid(cards)}
    {:else}
      <Text kind="muted">No items in {labels[lane]}.</Text>
    {/if}
  </Stack>
{/snippet}

{#snippet lanestack()}
  <Stack gap="0.85rem">
    {#each visiblelanes.filter((lane) => lanefilter !== "all" || itemsfor(lane).length > 0) as lane (lane)}
      {@render lanegroup(lane, itemsfor(lane))}
    {/each}
  </Stack>
{/snippet}

<Pane label="Project" skin="ground" {head}>
  <Retirebanner group={detail.group} />
  {@render repobar()}
  {@render filters()}
  {#if detail.items.length === 0}
    <Empty icon="board" title="No project items yet" hint="Create an item to track work across repositories.">
      {#if !locked}
        <Button size="sm" kind="primary" icon="plus" label="New Item" onclick={() => (dialog = { kind: "item" })} />
      {/if}
    </Empty>
  {:else if filtered.length === 0}
    <Empty icon="search" title="No matching items" hint="Clear the lane, repository, or search filter." />
  {:else}
    {@render lanestack()}
  {/if}
</Pane>

{#if !locked}
  <Modals {store} {project} {detail} bind:dialog />
  <Retiregroup group={detail.group} {store} bind:open={retiring} />
{/if}
