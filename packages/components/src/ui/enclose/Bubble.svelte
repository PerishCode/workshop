<script lang="ts">
import type { Snippet } from "svelte";
import type { Sign } from "@workshop/icon";
import Icon from "../mark/Icon.svelte";
import { bindtelemetry } from "../../telemetry";

export type Bubblechip = {
  label: string;
  icon?: Sign;
  tone?: "ok" | "warn" | "accent" | "neutral";
};

let {
  role = "agent",
  author,
  icon,
  badge,
  tone = "neutral",
  chips = [],
  meta,
  active = false,
  live = false,
  onclick,
  copy,
  extra,
  children,
}: {
  role?: "user" | "agent" | "relay" | "system";
  author?: string;
  icon?: Sign;
  badge?: string;
  tone?: "ok" | "warn" | "accent" | "neutral";
  chips?: Bubblechip[];
  meta?: string;
  active?: boolean;
  live?: boolean;
  onclick?: (event: MouseEvent) => void;
  copy?: Snippet;
  extra?: Snippet;
  children: Snippet;
} = $props();

const emit = bindtelemetry();
function expand(event: MouseEvent) {
  emit({ component: "Bubble", action: "expand", label: author, track: badge });
  onclick?.(event);
}
</script>

{#snippet who()}
  <span class="who">
    {#if live}
      <span class="pulse" aria-hidden="true"></span>
    {/if}
    {#if icon}
      <span class="glyph" data-tone={tone} aria-hidden="true"><Icon name={icon} size={14} /></span>
    {/if}
    {#if author}
      <span class="name">{author}</span>
    {/if}
    {#if badge}
      <span class="badge" data-tone={tone}>{badge}</span>
    {/if}
  </span>
{/snippet}

{#snippet topmeta()}
  {#if meta}
    <span class="meta">{meta}</span>
  {/if}
{/snippet}

{#snippet topcopy()}
  {#if copy}
    <span class="copy">{@render copy()}</span>
  {/if}
{/snippet}

{#snippet toptrail()}
  {#if meta || copy}
    <span class="trail">
      {@render topmeta()}
      {@render topcopy()}
    </span>
  {/if}
{/snippet}

{#snippet topbar()}
  {#if onclick}
    <div class="toprow">
      <button type="button" class="top interactive" aria-pressed={active} onclick={expand}>
        {@render who()}
        {@render topmeta()}
      </button>
      {@render topcopy()}
    </div>
  {:else if author || icon || badge || meta || live || copy}
    <div class="top">
      {@render who()}
      {@render toptrail()}
    </div>
  {/if}
{/snippet}

{#snippet chiprow()}
  {#each chips as chip (chip.label)}
    <span class="chip" data-tone={chip.tone ?? "neutral"}>
      {#if chip.icon}
        <Icon name={chip.icon} size={12} />
      {/if}
      {chip.label}
    </span>
  {/each}
{/snippet}

<article class={role} class:active>
  <div class="hit">
    {@render topbar()}
    <div class="body">{@render children()}</div>
  </div>
  {#if chips.length || extra}
    <div class="extra">
      {@render chiprow()}
      {@render extra?.()}
    </div>
  {/if}
</article>

<style>
@layer component {
  article {
    position: relative;
    display: grid;
    gap: 0.45rem;
    border: var(--stroke) solid transparent;
    border-radius: 0.75rem;
    min-width: 0;
    transition:
      background-color var(--motion),
      border-color var(--motion);
  }
  .user {
    align-self: flex-end;
    max-width: min(82%, 38rem);
    background: var(--surface);
    border-color: color-mix(in srgb, var(--accent) 24%, var(--edge));
    border-radius: 1rem 1rem 0.25rem 1rem;
    box-shadow:
      inset 0 1px 0 var(--sheen),
      var(--lift);
  }
  .user .hit {
    padding: 0.8rem 1.05rem;
  }
  .agent {
    width: 100%;
    background: transparent;
  }
  .agent:not(.active):hover {
    background: color-mix(in srgb, var(--hover) 45%, transparent);
  }
  .relay {
    width: 100%;
    background: color-mix(in srgb, var(--accent) 5%, var(--panel));
    border-color: color-mix(in srgb, var(--accent) 24%, var(--edge));
    border-inline-start: 2px solid color-mix(in srgb, var(--accent) 70%, var(--edge));
    border-radius: var(--radius);
    box-shadow: inset 0 1px 0 var(--sheen);
  }
  .system {
    width: 100%;
    background: color-mix(in srgb, var(--deck) 75%, transparent);
    border-color: var(--seam);
    border-radius: var(--radius);
    box-shadow: inset 0 1px 0 var(--glow);
  }
  .system .hit {
    padding: 0.55rem 0.85rem;
    gap: 0.35rem;
  }
  .system .name {
    color: var(--muted);
    font-size: var(--small);
    font-family: var(--mono);
    letter-spacing: 0.03em;
  }
  .system .body {
    color: var(--muted);
    font-size: var(--small);
  }
  .hit {
    display: grid;
    gap: 0.45rem;
    width: 100%;
    padding: 0.75rem 0.95rem;
    text-align: start;
    color: var(--ink);
    min-width: 0;
  }
  .active {
    background: var(--select);
    border-color: color-mix(in srgb, var(--accent) 46%, var(--edge));
  }
  .active::before {
    content: "";
    position: absolute;
    inset: 0.45rem auto 0.45rem 0;
    width: 2px;
    border-radius: 0 var(--pill) var(--pill) 0;
    background: var(--accent);
    pointer-events: none;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    min-width: 0;
    width: 100%;
    padding: 0.1rem 0;
    background: transparent;
    border: 0;
    color: inherit;
    font: inherit;
    text-align: start;
  }
  button.top {
    cursor: pointer;
    border-radius: 0.35rem;
    padding: 0.18rem 0.35rem;
    margin: -0.18rem -0.35rem;
    transition: background-color var(--motion);
  }
  button.top:hover {
    background: var(--hover);
  }
  button.top:hover .meta {
    color: var(--ink);
  }
  .who {
    display: inline-flex;
    align-items: center;
    flex-wrap: nowrap;
    gap: 0.42rem;
    min-width: 0;
  }
  .glyph {
    display: inline-flex;
    align-items: center;
    color: var(--muted);
    flex: none;
  }
  .glyph[data-tone="accent"],
  .relay .glyph[data-tone="neutral"] {
    color: var(--accent);
  }
  .glyph[data-tone="ok"] {
    color: var(--ok);
  }
  .glyph[data-tone="warn"] {
    color: var(--warn);
  }
  .name {
    font-weight: 600;
    color: var(--bright);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .badge,
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.08em 0.48em;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--edge);
    background: var(--surface);
    color: var(--muted);
    font-family: var(--mono);
    font-size: var(--small);
    font-weight: 600;
    letter-spacing: 0.02em;
    line-height: 1.4;
    white-space: nowrap;
  }
  .relay .badge[data-tone="neutral"],
  .badge[data-tone="accent"],
  .chip[data-tone="accent"] {
    border-color: color-mix(in srgb, var(--accent) 34%, var(--edge));
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
    color: var(--accent);
  }
  .badge[data-tone="ok"],
  .chip[data-tone="ok"] {
    border-color: color-mix(in srgb, var(--ok) 36%, var(--edge));
    background: color-mix(in srgb, var(--ok) 12%, var(--surface));
    color: var(--ok);
  }
  .badge[data-tone="warn"],
  .chip[data-tone="warn"] {
    border-color: color-mix(in srgb, var(--warn) 42%, var(--edge));
    background: color-mix(in srgb, var(--warn) 14%, var(--surface));
    color: var(--warn);
  }
  .meta {
    font-size: var(--small);
    font-family: var(--mono);
    font-variant-numeric: tabular-nums;
    color: var(--muted);
    white-space: nowrap;
    flex: none;
  }
  .toprow {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .toprow .top {
    flex: 1;
    min-width: 0;
  }
  .trail {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    flex: none;
  }
  .copy {
    display: inline-flex;
    align-items: center;
    flex: none;
    opacity: 0;
    transition: opacity var(--motion);
  }
  article:hover .copy,
  article:focus-within .copy,
  article.active .copy,
  .copy:has(:global([data-copied="true"])),
  .copy:has(:global([data-open="true"])) {
    opacity: 1;
  }
  @media (hover: none) {
    .copy {
      opacity: 0.72;
    }
  }
  .body {
    display: grid;
    gap: 0.45rem;
    min-width: 0;
    word-break: break-word;
  }
  .extra {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    padding: 0 0.95rem 0.75rem;
  }
  .extra:empty {
    display: none;
  }
  .pulse {
    width: 0.48rem;
    height: 0.48rem;
    border-radius: var(--pill);
    background: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 24%, transparent);
    flex: none;
    animation: workshop-bubble-pulse 1.8s ease-in-out infinite;
  }
  @keyframes workshop-bubble-pulse {
    0%,
    100% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 35%, transparent);
      opacity: 1;
    }
    50% {
      box-shadow: 0 0 0 4px transparent;
      opacity: 0.6;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pulse {
      animation: none;
    }
  }
  button.top:focus-visible {
    outline-offset: 1px;
  }
}
</style>
