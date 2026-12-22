<script lang="ts">
import {
  Thread,
  Bubble,
  Composer,
  Line,
  Stack,
  Button,
  Tag,
  Text,
  Empty,
  Menu,
  Prose,
  Segment,
  telemetryscope,
} from "@workshop/components";
import type { Groupstatus, Post, Postorigin } from "@workshop/client";
import { humanhandle, ishumanlabel, postauthor, unwrap, type Envelopematerial } from "../chat/envelope";
import type { Drill, Panel } from "../lib/store";
import { emptydrafts, groupdraft, type Drafts } from "../lib/drafts";
import { at } from "../lib/fixture";
import { clock, groupretired, tagsign, tone } from "../lib/format";
import { labeltone } from "../window/charter";
import Hintmenu from "./group/Hintmenu.svelte";
import Retirebanner from "./group/Retirebanner.svelte";
import Retiregroup from "./group/Retiregroup.svelte";

let {
  store,
  detail,
  drafts = emptydrafts(),
  drill,
  inspector,
  toggle,
  inspect,
  add,
  mode,
}: Panel & {
  drafts?: Drafts;
  drill: Drill | null;
  inspector: boolean;
  toggle: () => void;
  inspect: (target: Drill) => void;
  add: () => void;
  mode?: (next: "group" | "project" | "board") => void;
} = $props();

const pattern = /(?:^|\s)@([\p{L}\p{N}_.-]+)/gu;
const statuses: Groupstatus[] = ["active", "paused", "completed", "archived"];

let id = $derived(detail.group.id);
telemetryscope(() => ({ surface: "board", group_id: detail.group.id }));
let draft = $derived(groupdraft(drafts, id));
let body = $derived(draft.body);
let link = $derived(draft.link);
let wake = $derived(draft.wake);
let win = $derived(detail.postwindow);

function setdraft(patch: Partial<{ body: string; link: string; wake: boolean }>) {
  drafts.group[id] = { ...groupdraft(drafts, id), ...patch };
}
let latest = $derived(detail.posts.at(-1)?.seq ?? 0);
let activeagents = $derived(detail.agents.filter((agent) => !agent.retired_at));

$effect(() => {
  const target = id;
  store.select(target);
  if (store.api) void store.loadposts(target);
});
let mentions = $derived(Array.from(body.matchAll(pattern), (match) => match[1]));
let attached = $derived(detail.materials.find((row) => row.id === link));
let statusitems = $derived(
  statuses.map((next) => ({
    label: next[0].toUpperCase() + next.slice(1),
    selected: detail.group.status === next,
    onclick: () => store.patch(detail.group, next),
  })),
);
let mentionitems = $derived(
  activeagents.map((agent) => ({
    label: "@" + agent.name,
    onclick: () => mention(agent.name),
  })),
);
let attachitems = $derived([
  ...(link ? [{ label: "Remove attachment", onclick: () => setdraft({ link: "" }) }] : []),
  ...detail.materials.map((row) => ({
    label: row.name + " v" + row.version,
    onclick: () => setdraft({ link: row.id }),
  })),
]);

function mention(name: string) {
  const prefix = body.trimEnd();
  setdraft({ body: (prefix ? prefix + " " : "") + "@" + name + " " });
}

function label(key: string) {
  const file = detail.materials.find((value) => value.id === key);
  return file ? file.name + " v" + file.version : key;
}

function agentname(agentid: string) {
  return detail.agents.find((item) => item.id === agentid)?.name ?? agentid;
}

function ishuman(name: string) {
  return ishumanlabel(name);
}

function postorigin(row: Post): Postorigin {
  if (row.origin) return row.origin;
  if (row.author_agent_id) return "agent";
  const lower = row.author_label.toLowerCase();
  if (lower === "workshop" || lower === "system") return "system";
  return "human";
}

function postrole(row: Post): "user" | "agent" | "system" {
  const kind = postorigin(row);
  if (kind === "system") return "system";
  return kind === "agent" ? "agent" : "user";
}

function unpack(row: Post) {
  return unwrap(row.body, {
    origin: postorigin(row),
    author: postauthor(row, detail.agents),
    event: row.system_event,
    groups: store.data.groups,
    agents: detail.agents,
    posts: detail.posts,
    secretaryid: store.data.secretary?.group_id,
    group: detail.group,
  });
}

function post() {
  if (!body.trim()) return;
  const message = { author_label: humanhandle, body, mentions, material_ids: link ? [link] : [], wake };
  const woken = wake
    ? activeagents
        .filter((agent) => mentions.some((name) => name.toLowerCase() === agent.name.toLowerCase()))
        .map((agent) => agent.id)
    : [];
  return store.run(
    "",
    async (api) => (await api.createPost(id, message)).post,
    (): Post => ({
      id: store.id(),
      seq: latest + 1,
      group_id: id,
      author_agent_id: null,
      author_label: message.author_label,
      origin: "human",
      body: message.body,
      mentions: message.mentions,
      woke_agent_ids: woken,
      material_ids: message.material_ids,
      created_at: at,
    }),
    (data) => {
      store.change({ type: "post_created", data });
      setdraft({ body: "", link: "" });
    },
  );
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
      bind:value={() => "board", (next) => mode?.(next as "group" | "project" | "board")}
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
    <Retirebanner group={detail.group} />
  </Stack>
{/snippet}

{#snippet postextra(row: Post, extra: Envelopematerial[])}
  {#if row.mentions.some(ishuman)}
    <Tag tone="warn" dot>Needs input</Tag>
  {/if}
  {#each row.mentions as name}
    <Tag tone={ishuman(name) ? "warn" : "accent"}>@{name.replace(/^@/, "")}</Tag>
  {/each}
  {#each row.woke_agent_ids as target}
    <Tag tone="ok" dot>Woke {agentname(target)}</Tag>
  {/each}
  {#each row.material_ids as key}
    <Button
      size="sm"
      kind="ghost"
      icon="clip"
      label={label(key)}
      onclick={() => inspect({ kind: "material", id: key })}
    />
  {/each}
  {#each extra.filter((item) => !row.material_ids.includes(item.id)) as item (item.id)}
    <Button
      size="sm"
      kind="ghost"
      icon="clip"
      label={label(item.id)}
      onclick={() => inspect({ kind: "material", id: item.id })}
    />
  {/each}
{/snippet}

{#snippet postitem(row: Post)}
  {@const active = drill?.kind === "post" && drill.id === row.id}
  {@const kind = postrole(row)}
  {@const parsed = unpack(row)}
  <Bubble
    role={kind}
    author={parsed.author}
    icon={parsed.icon}
    badge={parsed.badge}
    tone={parsed.tone}
    chips={parsed.chips}
    meta={"#" + row.seq + " · " + clock(row.created_at)}
    {active}
    onclick={() => inspect({ kind: "post", id: row.id })}
  >
    <Prose text={parsed.body} />
    {#snippet extra()}
      {@render postextra(row, parsed.materials)}
    {/snippet}
  </Bubble>
{/snippet}

{#snippet tray()}
  {#if attached}
    <Tag tone="accent">{attached.name} v{attached.version}</Tag>
    <Button size="sm" kind="ghost" icon="close" label="Clear" onclick={() => setdraft({ link: "" })} />
  {/if}
{/snippet}

{#snippet leftbar()}
  {#if mentionitems.length}
    <Menu label="@ Mention" size="sm" kind="ghost" place="up" items={mentionitems} />
  {/if}
  {#if attachitems.length}
    <Menu label="Attach" icon="clip" size="sm" kind="ghost" place="up" items={attachitems} />
  {/if}
  <Button
    size="sm"
    kind={wake ? "secondary" : "ghost"}
    label={wake ? "Wake on @" : "Notify only"}
    onclick={() => setdraft({ wake: !wake })}
  />
{/snippet}

{#snippet rightbar()}
  <Button
    size="sm"
    kind="primary"
    icon="send"
    label={wake && mentions.length ? "Post & Wake" : "Post"}
    disabled={!body.trim()}
    onclick={post}
  />
{/snippet}

{#snippet foot()}
  {#if locked}
    <Retirebanner group={detail.group} />
  {:else}
    <Composer
      label="Group message"
      track="board-post"
      placeholder="Message the group or @agent to hand off work…"
      bind:value={() => body, (value) => setdraft({ body: value })}
      top={attached ? tray : undefined}
      left={leftbar}
      right={rightbar}
      onsubmit={post}
    />
  {/if}
{/snippet}

{#snippet blank()}
  <Empty icon="board" title="Start the group thread" hint="Post a goal, @mention an agent, or attach a material.">
    {#if !activeagents.length && !locked}
      <Button size="sm" kind="primary" icon="plus" label="Spawn Agent" onclick={add} />
    {/if}
  </Empty>
{/snippet}

<Thread
  label="Group conversation"
  key={detail.group.id}
  {head}
  {foot}
  hasolder={win?.hasolder ?? false}
  hasnewer={win?.hasnewer ?? false}
  loadingolder={Boolean(win?.loaded && win?.loadingolder)}
  loadingnewer={win?.loadingnewer ?? false}
  onolder={() => store.loadolderposts(id)}
  onnewer={() => store.loadnewerposts(id)}
>
  {#each detail.posts as row (row.id)}
    {@render postitem(row)}
  {:else}
    {#if !win?.loadingolder}
      {@render blank()}
    {/if}
  {/each}
</Thread>

{#if !locked}
  <Retiregroup group={detail.group} {store} bind:open={retiring} />
{/if}
