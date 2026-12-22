<script lang="ts">
import { tick } from "svelte";
import Icon from "../mark/Icon.svelte";
import type { Sign } from "@workshop/icon";
import { flatten, reorder, step } from "../../bone/tree";

export type Treenode = {
  id: string;
  label: string;
  meta?: string;
  sub?: string;
  badge?: string;
  badgetone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  icon?: Sign;
  signal?: Sign;
  solid?: boolean;
  tone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  dot?: boolean;
  pulse?: boolean;
  title?: string;
  active?: boolean;
  expanded?: boolean;
  muted?: boolean;
  onclick?: () => void;
  children?: Treenode[];
};

let {
  label,
  items,
  draggable = false,
  onreorder,
}: {
  label: string;
  items: Treenode[];
  draggable?: boolean;
  onreorder?: (ids: string[]) => void;
} = $props();

let overrides = $state<Record<string, boolean>>({});
let focused = $state("");
let root = $state<HTMLElement>();
let dragging = $state("");
let target = $state("");
let edge = $state<"before" | "after">("before");

let entries = $derived(flatten(items, overrides));
let active = $derived(
  entries.some((entry) => entry.id === focused)
    ? focused
    : (entries.find((entry) => entry.node.active)?.id ?? entries[0]?.id ?? ""),
);

const haschildren = (node: Treenode) => Boolean(node.children?.length);
const isopen = (node: Treenode) => overrides[node.id] ?? node.expanded ?? false;
const toggle = (node: Treenode) => {
  overrides = { ...overrides, [node.id]: !isopen(node) };
};

function choose(node: Treenode) {
  focused = node.id;
  if (haschildren(node) && !isopen(node)) overrides = { ...overrides, [node.id]: true };
  node.onclick?.();
}

async function movefocus(id: string) {
  focused = id;
  await tick();
  if (!root) return;
  const escaped = typeof CSS !== "undefined" && CSS.escape ? CSS.escape(id) : id.replace(/"/g, '\\"');
  root.querySelector<HTMLButtonElement>('[data-node="' + escaped + '"]')?.focus();
}

function keydown(event: KeyboardEvent, node: Treenode) {
  const action = step(entries, node.id, event.key);
  if (!action) return;
  event.preventDefault();
  if (action.kind === "focus") void movefocus(action.id);
  else overrides = { ...overrides, [action.id]: action.open };
}

function dragstart(event: DragEvent, id: string) {
  dragging = id;
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", id);
  }
}

function dragover(event: DragEvent, id: string) {
  if (!dragging || dragging === id) return;
  event.preventDefault();
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
  edge = event.clientY >= rect.top + rect.height / 2 ? "after" : "before";
  target = id;
}

function dragleave(id: string) {
  if (target === id) target = "";
}

function drop(event: DragEvent, id: string) {
  event.preventDefault();
  const source = dragging || event.dataTransfer?.getData("text/plain") || "";
  const next = reorder(
    items.map((item) => item.id),
    source,
    id,
    edge === "after",
  );
  dragging = "";
  target = "";
  if (next) onreorder?.(next);
}

function dragend() {
  dragging = "";
  target = "";
}
</script>

{#snippet signal(node: Treenode)}
  {#if node.signal}
    <span class="signal" aria-hidden="true">
      <Icon name={node.signal} size={13} solid={node.solid} pulse={node.pulse} />
    </span>
  {/if}
{/snippet}

{#snippet text(node: Treenode)}
  <span class="name">{node.label}</span>
  {#if node.meta}
    <span class="meta">{node.meta}</span>
  {/if}
  {#if node.badge}
    <span class="badge" data-badge={node.badgetone ?? "neutral"}>{node.badge}</span>
  {/if}
{/snippet}

{#snippet body(node: Treenode)}
  {#if node.sub}
    <span class="stack">
      <span class="main">{@render text(node)}</span>
      <span class="sub">{node.sub}</span>
    </span>
  {:else}
    {@render text(node)}
  {/if}
{/snippet}

{#snippet row(node: Treenode, open: boolean, top: boolean)}
  {@const expandable = haschildren(node)}
  <div
    class="item"
    role="presentation"
    class:active={node.active}
    class:muted={node.muted}
    class:tall={Boolean(node.sub)}
    class:leaf={!expandable}
    data-tone={node.tone ?? "neutral"}
    data-dragging={top && dragging === node.id ? "true" : undefined}
    data-drop={top && target === node.id ? edge : undefined}
    draggable={top && draggable}
    ondragstart={top && draggable ? (event) => dragstart(event, node.id) : undefined}
    ondragover={top && draggable ? (event) => dragover(event, node.id) : undefined}
    ondragleave={top && draggable ? () => dragleave(node.id) : undefined}
    ondrop={top && draggable ? (event) => drop(event, node.id) : undefined}
    ondragend={top && draggable ? dragend : undefined}
  >
    {#if top && draggable}
      <span class="grip" aria-hidden="true"><Icon name="grip" size={11} /></span>
    {/if}
    {#if expandable}
      <button
        type="button"
        tabindex="-1"
        class="toggle"
        aria-label={(open ? "Collapse " : "Expand ") + node.label}
        onclick={() => toggle(node)}
      >
        <span class="caret" class:open aria-hidden="true"><Icon name="chevron" size={12} /></span>
      </button>
    {/if}
    <button
      type="button"
      role="treeitem"
      class="node"
      tabindex={active === node.id ? 0 : -1}
      data-node={node.id}
      title={node.title || undefined}
      aria-selected={Boolean(node.active)}
      aria-expanded={expandable ? open : undefined}
      onfocus={() => (focused = node.id)}
      onkeydown={(event) => keydown(event, node)}
      onclick={() => choose(node)}
    >
      {#if node.dot}
        <i class="dot" class:pulse={node.pulse} aria-hidden="true"></i>
      {/if}
      {@render signal(node)}
      {#if node.icon}
        <span class="glyph" aria-hidden="true"><Icon name={node.icon} size={13} /></span>
      {/if}
      {@render body(node)}
    </button>
  </div>
{/snippet}

{#snippet subtree(children: Treenode[])}
  <div role="group" class="children">
    {#each children as child (child.id)}
      {@render branch(child, false)}
    {/each}
  </div>
{/snippet}

{#snippet branch(node: Treenode, top: boolean)}
  {@const open = isopen(node)}
  <div class="group">
    {@render row(node, open, top)}
    {#if node.children && open && node.children.length > 0}
      {@render subtree(node.children)}
    {/if}
  </div>
{/snippet}

<div role="tree" aria-label={label} class="tree" bind:this={root}>
  {#each items as item (item.id)}
    {@render branch(item, true)}
  {/each}
</div>

<style>
@layer component {
  .tree,
  .group,
  .children {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
  }
  .children {
    margin-left: 0.25rem;
    padding-left: 0.25rem;
    border-left: var(--stroke) solid var(--edge);
  }
  .item {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
    border-radius: var(--radius);
    border: var(--stroke) solid transparent;
    transition:
      background-color var(--motion),
      border-color var(--motion),
      box-shadow var(--motion);
  }
  .item:not(.active):hover {
    background: var(--hover);
    border-color: var(--edge);
  }
  .item.active {
    background: var(--select);
    border-color: color-mix(in srgb, var(--accent) 42%, var(--edge));
  }
  .item.active::before {
    content: "";
    position: absolute;
    inset: 0.25rem auto 0.25rem 0;
    width: 2px;
    border-radius: 0 var(--pill) var(--pill) 0;
    background: var(--accent);
    pointer-events: none;
  }
  .item[data-dragging="true"] {
    opacity: 0.45;
  }
  .item[data-drop="before"] {
    box-shadow:
      inset 0 2px 0 0 var(--accent),
      0 -2px 8px color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .item[data-drop="after"] {
    box-shadow:
      inset 0 -2px 0 0 var(--accent),
      0 2px 8px color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .grip {
    position: absolute;
    left: 0.08rem;
    top: 50%;
    transform: translateY(-50%);
    width: 0.7rem;
    display: inline-flex;
    align-items: center;
    color: var(--muted);
    opacity: 0;
    cursor: grab;
    transition: opacity var(--motion);
  }
  .item:hover .grip,
  .item:focus-within .grip {
    opacity: 1;
  }
  .tall {
    align-items: flex-start;
  }
  .tall .node {
    min-height: 2.35rem;
    padding: 0.24rem 0.35rem 0.24rem 0.1rem;
    align-items: flex-start;
  }
  .tall :is(.dot, .signal, .glyph) {
    margin-top: 0.3rem;
  }
  .stack {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 0.05rem;
  }
  .main {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }
  .sub {
    font-size: calc(var(--small) * 0.88);
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .toggle {
    flex: none;
    width: 0.9rem;
    height: var(--compact);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--muted);
    border-radius: var(--radius);
  }
  .toggle:hover {
    color: var(--ink);
  }
  .caret {
    display: inline-flex;
    transition: transform var(--motion);
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .node {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-height: var(--compact);
    padding: 0.2rem 0.35rem 0.2rem 0.1rem;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: var(--size);
    text-align: start;
  }
  .leaf .node {
    padding-left: 0.35rem;
  }
  .muted .node {
    color: var(--muted);
  }
  .active .node {
    color: var(--bright);
  }
  [data-tone="ok"] {
    --tint: var(--ok);
  }
  [data-tone="warn"] {
    --tint: var(--warn);
  }
  [data-tone="danger"] {
    --tint: var(--danger);
  }
  [data-tone="accent"] {
    --tint: var(--accent);
  }
  .dot {
    flex: none;
    width: 0.44rem;
    height: 0.44rem;
    border-radius: var(--pill);
    background: var(--tint, var(--rim));
  }
  [data-tone="ok"] .dot.pulse {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--ok) 25%, transparent);
  }
  .pulse {
    animation: workshop-tree-pulse 1.6s ease-in-out infinite;
  }
  .signal {
    flex: none;
    display: inline-flex;
    align-items: center;
    color: var(--tint, var(--muted));
  }
  .glyph {
    flex: none;
    display: inline-flex;
    color: var(--muted);
  }
  .active .glyph {
    color: var(--accent);
  }
  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 550;
  }
  .meta {
    flex: 0 1 auto;
    font-family: var(--mono);
    font-size: var(--small);
    color: var(--muted);
    max-width: 5rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    flex: none;
    padding: 0 0.36rem;
    border-radius: var(--pill);
    line-height: 1rem;
    font-family: var(--mono);
    font-size: var(--small);
    font-weight: 600;
    color: var(--muted);
    background: color-mix(in srgb, var(--ink) 7%, transparent);
    border: var(--stroke) solid color-mix(in srgb, var(--edge) 80%, transparent);
  }
  .badge[data-badge="ok"] {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 12%, transparent);
    border-color: color-mix(in srgb, var(--ok) 35%, transparent);
  }
  .badge[data-badge="warn"] {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 12%, transparent);
    border-color: color-mix(in srgb, var(--warn) 35%, transparent);
  }
  .badge[data-badge="danger"] {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, transparent);
    border-color: color-mix(in srgb, var(--danger) 38%, transparent);
  }
  .badge[data-badge="accent"] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  }
  button:focus-visible {
    outline-offset: -2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
    }
  }
  @keyframes workshop-tree-pulse {
    0%,
    100% {
      opacity: 1;
    }
    50% {
      opacity: 0.35;
    }
  }
}
</style>
