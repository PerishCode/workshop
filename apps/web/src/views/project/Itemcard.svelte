<script lang="ts">
import { Button, Card, Icon, Line, Menu, Note, Stack, Tag, Text } from "@workshop/components";
import type { Checkout, Item, Itemlane, Project } from "@workshop/client";
import { clock, digest, path as formatpath, groupretired, repo as reponame, tone } from "../../lib/format";
import { labels, lanes } from "../../lib/project";
import type { view } from "../../lib/store";

let {
  item,
  project,
  detail,
  checkout,
  move,
  edit,
  open,
  finish,
  verify,
  integrate,
  remove,
}: {
  item: Item;
  project: Project;
  detail: ReturnType<typeof view>;
  checkout?: Checkout;
  move: (item: Item, lane: Itemlane) => void;
  edit: (item: Item) => void;
  open: (item: Item) => void;
  finish: (item: Item, checkout: Checkout) => void;
  verify: (item: Item) => void;
  integrate: (item: Item) => void;
  remove: (item: Item) => void;
} = $props();

let repo = $derived.by(() => {
  if (!item.repo_root) return "";
  const match = project.repos.find((row) => row.repo_root === item.repo_root);
  return match ? match.alias : reponame(item.repo_root);
});
let assignee = $derived(
  item.assignee_agent_id ? detail.agents.find((row) => row.id === item.assignee_agent_id) : undefined,
);
let locked = $derived(groupretired(detail.group));
let latest = $derived(item.verifications.at(-1));
let evidence = $derived(
  latest?.material_id ? detail.materials.find((row) => row.id === latest.material_id) : undefined,
);
let laneitems = $derived(
  lanes.map((next) => ({
    label: labels[next],
    selected: item.lane === next,
    onclick: () => move(item, next),
  })),
);
let canfinish = $derived(
  checkout && (checkout.state === "active" || checkout.state === "verified" || checkout.state === "retained"),
);
</script>

{#snippet badges()}
  <Line flow="fold" gap="0.35rem">
    <Tag tone="accent"><Text kind="mono">{item.key}</Text></Tag>
    <Tag tone={tone(item.priority)}>{item.priority.toUpperCase()}</Tag>
    <Tag tone={tone(item.lane)} dot>{labels[item.lane]}</Tag>
    {#if item.wave}
      <Tag>{item.wave}</Tag>
    {/if}
    {#if item.external_ref}
      <Tag><Text kind="mono">{item.external_ref}</Text></Tag>
    {/if}
  </Line>
{/snippet}

{#snippet repotag()}
  {#if repo}
    <Tag>
      <Icon name="folder" size={12} />
      <Text kind="mono">{repo}{item.base_branch ? " · " + item.base_branch : ""}</Text>
    </Tag>
  {/if}
{/snippet}

{#snippet assigneetag()}
  {#if assignee}
    <Tag>
      <Icon name="seat" size={12} />
      {assignee.name}
    </Tag>
  {/if}
{/snippet}

{#snippet metadata()}
  {#if repo || assignee || item.task_ids.length}
    <Line flow="fold" gap="0.35rem">
      {@render repotag()}
      {@render assigneetag()}
      {#if item.task_ids.length}
        <Tag>{item.task_ids.length} {item.task_ids.length === 1 ? "task" : "tasks"}</Tag>
      {/if}
    </Line>
  {/if}
{/snippet}

{#snippet worktree()}
  {#if checkout}
    <Line flow="fold" gap="0.35rem">
      <Tag tone={tone(checkout.state)} dot>
        <Icon name="branch" size={12} />
        <Text kind="mono">{checkout.branch}</Text>
      </Tag>
      <Tag tone={tone(checkout.state)}>{checkout.state}</Tag>
      {#if checkout.head_sha}
        <Tag><Text kind="mono">{digest(checkout.head_sha)}</Text></Tag>
      {/if}
      <Text kind="mono">{formatpath(checkout.worktree_path)}</Text>
    </Line>
  {/if}
{/snippet}

{#snippet checks()}
  {#if latest}
    <Line flow="fold" gap="0.35rem">
      <Tag tone={latest.passed ? "ok" : "danger"} dot>
        {latest.passed ? "Verified" : "Failed"}
        {item.verifications.length > 1 ? "(" + item.verifications.length + ")" : ""}
      </Tag>
      <Text kind="mono">{latest.command}</Text>
      {#if latest.head_sha}
        <Tag><Text kind="mono">{digest(latest.head_sha)}</Text></Tag>
      {/if}
      {#if evidence}
        <Tag>{evidence.name} v{evidence.version}</Tag>
      {/if}
      <Text kind="muted">{latest.actor} · {clock(latest.at)}</Text>
    </Line>
  {/if}
{/snippet}

{#snippet actions()}
  <Menu label="Move" size="sm" kind="ghost" items={laneitems} />
  <Button size="sm" kind="ghost" label="Edit" onclick={() => edit(item)} />
  {#if !checkout || checkout.state === "retired"}
    <Button size="sm" icon="branch" label="Open Checkout" onclick={() => open(item)} />
  {:else if canfinish}
    <Button size="sm" kind="ghost" icon="branch" label="Finish Checkout" onclick={() => finish(item, checkout)} />
  {/if}
  <Button size="sm" icon="check" label="Verify" onclick={() => verify(item)} />
  {#if !item.integration}
    <Button size="sm" kind="primary" label="Confirm Integration" onclick={() => integrate(item)} />
  {/if}
  <Button size="sm" kind="danger" icon="trash" aria="Delete item" onclick={() => remove(item)} />
{/snippet}

{#snippet integration()}
  {#if item.integration}
    <Note tone="ok">
      <Line flow="fold" gap="0.4rem">
        <Tag tone="ok" dot>Integrated</Tag>
        <Text kind="mono">{item.integration.target_branch} · {digest(item.integration.merge_sha)}</Text>
        <Text kind="muted">by {item.integration.confirmed_by} · {clock(item.integration.at)}</Text>
      </Line>
    </Note>
  {/if}
{/snippet}

<Card
  mark={item.integration ? "ok" : item.priority === "p0" ? "warn" : "neutral"}
  actions={locked ? undefined : actions}
>
  <Stack gap="0.35rem">
    {@render badges()}
    <Text kind="heading" as="h3">{item.title}</Text>
    {#if item.summary}
      <Text kind="muted" block>{item.summary}</Text>
    {/if}
    {@render metadata()}
    {@render worktree()}
    {@render checks()}
    {@render integration()}
  </Stack>
</Card>
