<script lang="ts" module>
export type Provenance = {
  group: string;
  groupid?: string;
  interactionid?: string;
  taskid?: string;
  path?: string;
  scope?: string;
  route?: string;
  reviewed?: boolean;
  task?: string;
};
</script>

<script lang="ts">
import { extractentities, parsefact, tokenize } from "@workshop/interact";
import type { Entitykind, Factspan, Parsedfact, Priority } from "@workshop/interact";
import type { Sign } from "@workshop/icon";
import Icon from "../mark/Icon.svelte";
import { bindtelemetry } from "../../telemetry";

let {
  provenance,
  title,
  meta,
  countdown,
  priority = "normal",
  note,
  facts = [],
  onopengroup,
}: {
  provenance?: Provenance;
  title?: string;
  meta?: string;
  countdown?: string;
  priority?: Priority;
  note?: string;
  facts?: string[];
  onopengroup?: () => void;
} = $props();

const emit = bindtelemetry();
const icons: Record<Entitykind, Sign> = { issue: "board", pr: "branch", material: "file" };

let visible = $derived(facts.slice(0, 3));
let parsed = $derived(visible.map(parsefact));
let entities = $derived(extractentities(title, visible, note));
let trimmednote = $derived(note?.trim() ?? "");
let notespans = $derived(trimmednote ? tokenize(trimmednote) : []);
let hasbar = $derived(Boolean(provenance?.group || provenance?.route || provenance?.task || meta));
let hashead = $derived(Boolean(title || countdown || priority !== "normal"));

function opengroup() {
  emit({ component: "Interact", action: "opengroup", label: provenance?.group });
  onopengroup?.();
}
</script>

{#snippet spans(list: Factspan[])}
  {#each list as item, index (index)}
    {#if item.kind === "code"}
      <code>{item.text}</code>
    {:else}
      {item.text}
    {/if}
  {/each}
{/snippet}

{#snippet sourcepill()}
  {#if provenance?.group && onopengroup}
    <button
      type="button"
      class="group"
      title={provenance.scope || provenance.path || provenance.group}
      onclick={opengroup}
    >
      <Icon name="formation" size={12} />
      <span>{provenance.group}</span>
      <span class="jump" aria-hidden="true">↗</span>
    </button>
  {:else if provenance?.group}
    <span class="group static" title={provenance.scope || provenance.path || provenance.group}>
      <Icon name="formation" size={12} />
      <span>{provenance.group}</span>
    </span>
  {:else if meta}
    <span class="meta">{meta}</span>
  {/if}
{/snippet}

{#snippet provenancebar()}
  <div class="bar">
    {@render sourcepill()}
    {#if provenance?.route}
      <span class="route" data-tone={provenance.reviewed ? "accent" : "neutral"}>{provenance.route}</span>
    {/if}
    {#if provenance?.task}
      <span class="task" title={provenance.task}>
        <Icon name="task" size={12} />
        <span>{provenance.task}</span>
      </span>
    {/if}
  </div>
{/snippet}

{#snippet headline()}
  {#if hashead}
    <div class="head">
      {#if title}
        <strong>{title}</strong>
      {/if}
      {#if priority !== "normal"}
        <span class="badge" data-priority={priority}>{priority}</span>
      {/if}
      {#if countdown}
        <span class="count">{countdown}</span>
      {/if}
    </div>
  {/if}
  {#if provenance?.path && provenance.path !== provenance.group}
    <small class="path">{provenance.path}</small>
  {/if}
{/snippet}

{#snippet chiprow()}
  <div class="chips" aria-label="Referenced entities">
    {#each entities as entity (entity.kind + ":" + entity.value)}
      <span class="chip" data-kind={entity.kind} title={entity.value}>
        <Icon name={icons[entity.kind]} size={11} />
        <span>{entity.label}</span>
      </span>
    {/each}
  </div>
{/snippet}

{#snippet notebanner()}
  <div class="callout" role="note">
    <div class="callouthead">
      <Icon name="secretary" size={13} />
      <span>{provenance?.reviewed ? "秘书处复核" : "Review note"}</span>
    </div>
    <p class="calloutbody">{@render spans(notespans)}</p>
  </div>
{/snippet}

{#snippet factrow(item: Parsedfact)}
  <li class="fact" data-tone={item.tone}>
    {#if item.tag}
      <span class="tag" data-tone={item.tone}>{item.tag}</span>
    {/if}
    {#if item.spans.length}
      <span class="body">{@render spans(item.spans)}</span>
    {/if}
  </li>
{/snippet}

{#snippet factlist()}
  <ul class="facts">
    {#each parsed as item, index (index)}
      {@render factrow(item)}
    {/each}
  </ul>
{/snippet}

<header class="brief">
  {#if hasbar}
    {@render provenancebar()}
  {/if}
  {@render headline()}
  {#if entities.length}
    {@render chiprow()}
  {/if}
  {#if trimmednote}
    {@render notebanner()}
  {/if}
  {#if parsed.length}
    {@render factlist()}
  {/if}
</header>

<style>
@layer component {
  .brief {
    display: grid;
    gap: 0.45rem;
    min-width: 0;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    padding-bottom: 0.4rem;
    border-bottom: var(--stroke) solid var(--seam);
    min-width: 0;
  }
  .group {
    display: inline-flex;
    align-items: center;
    gap: 0.32rem;
    padding: 0.16rem 0.52rem;
    border-radius: var(--pill);
    border: var(--stroke) solid color-mix(in srgb, var(--accent) 44%, var(--edge));
    background: color-mix(in srgb, var(--accent) 14%, var(--surface));
    color: var(--bright);
    font-size: var(--small);
    font-weight: 600;
    line-height: 1.35;
    max-width: 100%;
  }
  button.group {
    cursor: pointer;
    transition:
      background-color var(--motion),
      border-color var(--motion);
  }
  button.group:hover {
    background: color-mix(in srgb, var(--accent) 24%, var(--surface));
    border-color: var(--accent);
  }
  .jump {
    color: var(--accent);
    font-weight: 700;
  }
  .route,
  .task {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    padding: 0.12rem 0.45rem;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--edge);
    background: var(--panel);
    color: var(--ink);
    font-size: var(--small);
    font-weight: 600;
    line-height: 1.35;
    max-width: 100%;
  }
  .route[data-tone="accent"] {
    border-color: color-mix(in srgb, var(--accent) 36%, var(--edge));
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
    color: var(--accent);
  }
  .task {
    color: var(--muted);
    font-weight: 500;
  }
  .task span,
  .group span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta,
  .path {
    color: var(--muted);
    font-size: var(--small);
  }
  .head {
    display: flex;
    align-items: center;
    gap: var(--gap);
    min-width: 0;
  }
  .head strong {
    flex: 1;
    color: var(--bright);
    min-width: 0;
  }
  .badge {
    padding: 0 0.4rem;
    border-radius: var(--pill);
    font-size: var(--small);
    font-weight: 600;
    text-transform: uppercase;
    color: var(--warn);
    border: var(--stroke) solid var(--warn);
  }
  .badge[data-priority="critical"] {
    color: var(--danger);
    border-color: var(--danger);
  }
  .count {
    font-family: var(--mono);
    font-size: var(--small);
    color: var(--muted);
    white-space: nowrap;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.28rem;
    padding: 0.1rem 0.45rem;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--rim);
    background: var(--code);
    color: var(--bright);
    font-family: var(--mono);
    font-size: var(--small);
    font-weight: 600;
    line-height: 1.35;
  }
  .chip[data-kind="issue"] {
    border-color: color-mix(in srgb, var(--accent) 40%, var(--edge));
    background: color-mix(in srgb, var(--accent) 11%, var(--surface));
    color: var(--accent);
  }
  .chip[data-kind="pr"] {
    border-color: color-mix(in srgb, var(--ok) 40%, var(--edge));
    background: color-mix(in srgb, var(--ok) 11%, var(--surface));
    color: var(--ok);
  }
  .callout {
    display: grid;
    gap: 0.25rem;
    padding: 0.45rem 0.65rem;
    border-radius: var(--radius);
    border: var(--stroke) solid color-mix(in srgb, var(--warn) 34%, var(--edge));
    border-inline-start: 3px solid var(--warn);
    background: color-mix(in srgb, var(--warn) 10%, var(--surface));
  }
  .callouthead {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    color: var(--warn);
    font-size: var(--small);
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .calloutbody {
    margin: 0;
    color: var(--ink);
    line-height: var(--lead);
  }
  .facts {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.32rem;
  }
  .fact {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.38rem;
    padding: 0.24rem 0.45rem;
    border-radius: var(--radius);
    border-inline-start: 2px solid var(--edge);
    background: color-mix(in srgb, var(--panel) 55%, transparent);
    color: var(--ink);
    line-height: var(--lead);
  }
  .fact[data-tone="danger"] {
    border-inline-start-color: var(--danger);
    background: color-mix(in srgb, var(--danger) 8%, var(--surface));
  }
  .fact[data-tone="warn"] {
    border-inline-start-color: var(--warn);
    background: color-mix(in srgb, var(--warn) 8%, var(--surface));
  }
  .fact[data-tone="ok"] {
    border-inline-start-color: var(--ok);
    background: color-mix(in srgb, var(--ok) 8%, var(--surface));
  }
  .tag {
    display: inline-flex;
    align-items: center;
    padding: 0.04rem 0.4rem;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--rim);
    background: var(--panel);
    color: var(--bright);
    font-size: var(--small);
    font-weight: 700;
    line-height: 1.4;
    white-space: nowrap;
  }
  .tag[data-tone="danger"] {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 44%, var(--edge));
    background: color-mix(in srgb, var(--danger) 14%, var(--surface));
  }
  .tag[data-tone="warn"] {
    color: var(--warn);
    border-color: color-mix(in srgb, var(--warn) 44%, var(--edge));
    background: color-mix(in srgb, var(--warn) 14%, var(--surface));
  }
  .tag[data-tone="ok"] {
    color: var(--ok);
    border-color: color-mix(in srgb, var(--ok) 44%, var(--edge));
    background: color-mix(in srgb, var(--ok) 14%, var(--surface));
  }
  .body {
    flex: 1 1 12rem;
    min-width: 0;
  }
  code {
    padding: 0.04rem 0.32rem;
    border-radius: 0.25rem;
    border: var(--stroke) solid var(--edge);
    background: var(--code);
    color: var(--bright);
    font-family: var(--mono);
    font-size: 0.92em;
  }
}
</style>
