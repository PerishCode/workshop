<script lang="ts">
import { Button, Card, Empty, Grid, Icon, Line, Note, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Agent, Item, Material, Post, Snapshot, Stalledturn, Task } from "@workshop/client";
import { previewtext, unpackpost } from "../../../chat/envelope";
import { clock, duration, tone } from "../../../lib/format";
import { blankproject, labels } from "../../../lib/project";
import type { Drill, Panel } from "../../../lib/store";
import Taskcard from "../../../lib/components/Taskcard.svelte";
import Crew from "../Crew.svelte";

let {
  store,
  detail,
  snap,
  retired = $bindable(false),
  erroragents,
  urgenttasks,
  operatorposts,
  readyitems,
  timeouts,
  stalled,
  attention,
  inspect,
  openagent,
  add,
  mode,
}: Panel & {
  snap: Snapshot;
  retired?: boolean;
  erroragents: Agent[];
  urgenttasks: Task[];
  operatorposts: Post[];
  readyitems: Item[];
  timeouts: number;
  stalled: Stalledturn[];
  attention: number;
  inspect: (target: Drill) => void;
  openagent: (agentid: string) => void;
  add: () => void;
  mode?: (next: "group" | "project" | "board") => void;
} = $props();

let project = $derived(detail.project ?? blankproject(detail.group));
let activeitems = $derived(detail.items.filter((row) => row.lane === "in_progress" || row.lane === "in_review"));
let hasalerts = $derived(
  erroragents.length > 0 || readyitems.length > 0 || operatorposts.length > 0 || timeouts > 0 || stalled.length > 0,
);
let recentposts = $derived([...detail.posts].slice(-8).reverse());
let latestmaterials = $derived.by(() => {
  const byname = new Map<string, Material>();
  for (const row of detail.materials) {
    const prev = byname.get(row.name);
    if (!prev || row.version > prev.version) byname.set(row.name, row);
  }
  return [...byname.values()].slice(0, 5);
});
let recenttasks = $derived(
  detail.tasks
    .filter((row) => !urgenttasks.some((item) => item.id === row.id) && row.status !== "cancelled")
    .slice(0, 5),
);

const ownername = (agentid: string | null) =>
  agentid ? (detail.agents.find((row) => row.id === agentid)?.name ?? agentid) : "";
const preview = (text: string) => previewtext(text, 140);
const needsoperator = (row: Post) => row.mentions.some((name) => name.toLowerCase() === "operator");
const postinfo = (row: Post) => unpackpost(row, snap.groups, detail.agents, detail.group, snap.secretary?.group_id);
</script>

{#snippet projectaction()}
  <Button size="sm" kind="ghost" label="Open Project" onclick={() => mode?.("project")} />
{/snippet}

{#snippet boardaction()}
  <Button size="sm" kind="ghost" label="Open Board" onclick={() => mode?.("board")} />
{/snippet}

{#snippet alertrow(
  kind: "danger" | "ok" | "warn",
  badge: string,
  code: string,
  text: string,
  cta: string,
  hit: () => void,
)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line gap="0.35rem">
      <Tag tone={kind} dot={kind === "danger"}>{badge}</Tag>
      {#if code}
        <Text kind="mono">{code}</Text>
      {/if}
      <Text kind={kind === "warn" ? "body" : "heading"} as={kind === "warn" ? undefined : "span"}>{text}</Text>
    </Line>
    <Button size="sm" kind="ghost" label={cta} onclick={hit} />
  </Line>
{/snippet}

{#snippet alertlist()}
  <Stack gap="0.55rem">
    {#each erroragents as row (row.id)}
      {@render alertrow("danger", row.turn_state, "", row.name, "Inspect", () => openagent(row.id))}
    {/each}
    {#if timeouts > 0}
      {@render alertrow("warn", "timeout", "", `${timeouts} inbox timeout(s)`, "Board", () => mode?.("board"))}
    {/if}
    {#each stalled as row (row.turn_id)}
      {@render alertrow(
        "warn",
        "stalled",
        row.role,
        `${row.agent_name} · ${duration(row.elapsed_ms)} (${row.tool_count} tools)`,
        "Inspect",
        () => openagent(row.agent_id),
      )}
    {/each}
    {#each readyitems as row (row.id)}
      {@render alertrow("ok", "verified", row.key, row.title, "Project", () => mode?.("project"))}
    {/each}
    {#each operatorposts as row (row.id)}
      {@render alertrow("warn", "Needs input", "#" + row.seq, preview(row.body), "Inspect", () =>
        inspect({ kind: "post", id: row.id }),
      )}
    {/each}
  </Stack>
{/snippet}

{#snippet attentionqueue()}
  <Rule label="Attention Queue" />
  {#if !attention}
    <Note tone="ok">All clear. No pending decisions, operator mentions, turn errors, or verified items waiting.</Note>
  {:else}
    {#if hasalerts}
      <Card compact mark="warn">{@render alertlist()}</Card>
    {/if}
    {#each urgenttasks as task (task.id)}
      <Taskcard {store} {detail} {task} {inspect} />
    {/each}
  {/if}
{/snippet}

{#snippet itembadges(lane: Item["lane"], owner: string)}
  <Line gap="0.3rem">
    {#if owner}
      <Tag>{owner}</Tag>
    {/if}
    <Tag tone="accent">{labels[lane]}</Tag>
  </Line>
{/snippet}

{#snippet itemrow(item: Item)}
  {@const owner = ownername(item.assignee_agent_id)}
  <Card compact mark="accent" onclick={() => mode?.("project")} label={item.title}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line gap="0.35rem">
        <Text kind="mono">{item.key}</Text>
        <Text kind="heading" as="span">{item.title}</Text>
      </Line>
      {@render itembadges(item.lane, owner)}
    </Line>
  </Card>
{/snippet}

{#snippet repochips()}
  <Card compact>
    <Line flow="fold" gap="0.35rem">
      {#each project.repos as repo (repo.repo_root)}
        <Tag tone="accent">{repo.alias} · {repo.default_branch}</Tag>
      {/each}
    </Line>
  </Card>
{/snippet}

{#snippet deliverycard()}
  <Rule label="Active Delivery" action={projectaction} />
  {#if project.repos.length}
    {@render repochips()}
  {/if}
  {#each activeitems.slice(0, 6) as item (item.id)}
    {@render itemrow(item)}
  {:else}
    <Card compact>
      <Text kind="muted">No active delivery items.</Text>
    </Card>
  {/each}
{/snippet}

{#snippet postmeta(post: Post)}
  {@const info = postinfo(post)}
  <Line gap="0.35rem">
    <Icon name={info.icon} size={13} />
    <Text kind="heading" as="span">{info.author}</Text>
    {#if info.badge}
      <Tag tone={info.tone}>{info.badge}</Tag>
    {/if}
    {#if needsoperator(post)}
      <Tag tone="warn">Needs input</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet postcard(post: Post)}
  <Card compact onclick={() => inspect({ kind: "post", id: post.id })} label={"Inspect #" + post.seq}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      {@render postmeta(post)}
      <Text kind="mono">#{post.seq} · {clock(post.created_at)}</Text>
    </Line>
    <Text block kind="body">{preview(post.body)}</Text>
  </Card>
{/snippet}

{#snippet taskclip(id: string, count: number)}
  <Button size="sm" kind="ghost" icon="clip" label={String(count)} onclick={() => inspect({ kind: "material", id })} />
{/snippet}

{#snippet taskrow(task: Task)}
  <Card compact mark={tone(task.status)}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading" as="span">{task.title}</Text>
      <Tag tone={tone(task.status)}>{task.status}</Tag>
    </Line>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="muted">{task.kind} · {ownername(task.assignee_agent_id)}</Text>
      {#if task.material_ids.length}
        {@render taskclip(task.material_ids[0], task.material_ids.length)}
      {/if}
    </Line>
  </Card>
{/snippet}

{#snippet materialrow(file: Material)}
  <Card compact onclick={() => inspect({ kind: "material", id: file.id })} label={file.name}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line gap="0.35rem">
        <Icon name="file" size={13} />
        <Text kind="heading" as="span">{file.name}</Text>
      </Line>
      <Line gap="0.25rem">
        <Tag>{file.kind}</Tag>
        <Tag tone="accent">v{file.version}</Tag>
      </Line>
    </Line>
  </Card>
{/snippet}

{#snippet boardpanel()}
  <Stack gap="0.75rem">
    <Rule label="Recent Board" action={boardaction} />
    {#each recentposts as post (post.id)}
      {@render postcard(post)}
    {:else}
      <Empty icon="board" title="No board posts yet" hint="Open the Board to start coordinating with this group.">
        <Button size="sm" kind="secondary" label="Open Board" onclick={() => mode?.("board")} />
      </Empty>
    {/each}
    <Rule label="Recent Materials & Tasks" />
    {#each latestmaterials as file (file.id)}
      {@render materialrow(file)}
    {/each}
    {#each recenttasks as task (task.id)}
      {@render taskrow(task)}
    {/each}
    {#if !latestmaterials.length && !recenttasks.length}
      <Card compact><Text kind="muted">No materials or open tasks yet.</Text></Card>
    {/if}
  </Stack>
{/snippet}

<Grid columns={2} gap="0.9rem">
  <Stack gap="0.75rem">
    {@render attentionqueue()}
    <Crew {store} {detail} {snap} bind:retired {openagent} {add} />
    {@render deliverycard()}
  </Stack>
  {@render boardpanel()}
</Grid>
