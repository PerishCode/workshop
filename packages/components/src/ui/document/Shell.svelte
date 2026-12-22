<script lang="ts">
import type { Snippet } from "svelte";
import "../../token/tokens.scss";
import "../base.css";
import type { Tone, System } from "../../token";
import { Skin } from "../../bone";

let {
  tone = "dark",
  system = "folio",
  desk = false,
  head,
  rail,
  main,
  aside,
}: {
  tone?: Tone;
  system?: System;
  desk?: boolean;
  head?: Snippet;
  rail?: Snippet;
  main?: Snippet;
  aside?: Snippet;
} = $props();

const low = 208;
const high = 416;
const key = "workshop.rail";
const fallback = 264;

function stored() {
  try {
    const value = Number(globalThis.localStorage?.getItem(key));
    return value >= low && value <= high ? value : 0;
  } catch {
    return 0;
  }
}

function save(value: number) {
  try {
    if (value) globalThis.localStorage?.setItem(key, String(value));
    else globalThis.localStorage?.removeItem(key);
  } catch {
    return;
  }
}

function clamp(value: number) {
  return Math.round(Math.min(high, Math.max(low, value)));
}

let width = $state(stored());
let pane = $state<HTMLElement>();
let origin = 0;
let basis = 0;
let dragging = $state(false);

function grab(event: PointerEvent) {
  if (!pane) return;
  origin = event.clientX;
  basis = pane.getBoundingClientRect().width;
  dragging = true;
  (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
  event.preventDefault();
}

function move(event: PointerEvent) {
  if (dragging) width = clamp(basis + event.clientX - origin);
}

function release(event: PointerEvent) {
  if (!dragging) return;
  dragging = false;
  (event.currentTarget as HTMLElement).releasePointerCapture?.(event.pointerId);
  save(width);
}

function reset() {
  width = 0;
  save(0);
}

function nudge(event: KeyboardEvent) {
  const delta = event.key === "ArrowLeft" ? -16 : event.key === "ArrowRight" ? 16 : 0;
  if (!delta || !pane) return;
  event.preventDefault();
  width = clamp((width || pane.getBoundingClientRect().width) + delta);
  save(width);
}
</script>

<div
  class="workshop"
  class:desk
  class:dragging
  data-tone={tone}
  data-system={system}
  style:color-scheme={tone}
  style:--rail={width ? width + "px" : undefined}
>
  {#if head}
    <header {...Skin("deck")}>{@render head()}</header>
  {/if}
  {#if rail}
    <nav {...Skin("panel")} bind:this={pane}>
      {@render rail()}
      <div
        class="sash"
        role="slider"
        aria-label="Resize navigation"
        aria-orientation="vertical"
        aria-valuemin={low}
        aria-valuemax={high}
        aria-valuenow={width || fallback}
        tabindex="0"
        onpointerdown={grab}
        onpointermove={move}
        onpointerup={release}
        onpointercancel={release}
        ondblclick={reset}
        onkeydown={nudge}
      ></div>
    </nav>
  {/if}
  <main>{@render main?.()}</main>
  {#if aside}
    <aside {...Skin("surface")}>{@render aside()}</aside>
  {/if}
</div>

<style>
@layer component {
  div {
    display: grid;
    height: 100dvh;
    grid-template: auto minmax(0, 1fr) / auto minmax(0, 1fr) auto;
    background: var(--ground);
    color: var(--ink);
    font: var(--size) / var(--lead) var(--font);
  }
  header {
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: var(--bar);
    border-bottom: var(--stroke) solid var(--seam);
    padding: 0 var(--pad);
    gap: var(--gap);
    overflow-x: auto;
    white-space: nowrap;
  }
  header > :global(*) {
    flex: none;
  }
  nav,
  aside,
  main {
    overscroll-behavior: contain;
  }
  nav,
  aside {
    padding: var(--pad);
    overflow: auto;
  }
  nav {
    position: relative;
    width: var(--rail, 16.5rem);
    border-right: var(--stroke) solid var(--seam);
  }
  .sash {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 0.4rem;
    cursor: col-resize;
    touch-action: none;
    background: transparent;
    transition: background-color var(--motion);
  }
  .sash:hover,
  .sash:focus-visible,
  .dragging .sash {
    background: color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .dragging {
    user-select: none;
    cursor: col-resize;
  }
  aside {
    width: 18.5rem;
    border-left: var(--stroke) solid var(--seam);
  }
  main {
    grid-column: 2;
    overflow: auto;
    min-width: 0;
    min-height: 0;
  }
  .desk nav,
  .desk aside {
    padding: 0;
    overflow: hidden;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
  }
  .desk main {
    overflow: hidden;
    display: grid;
    grid-template-rows: minmax(0, 1fr);
  }
  @media (max-width: 72rem) {
    nav {
      width: min(var(--rail, 16.5rem), 15rem);
    }
    aside {
      width: 16.5rem;
    }
  }
  @media (max-width: 52rem) {
    div {
      height: auto;
      min-height: 100dvh;
      grid-template: auto auto minmax(0, 1fr) auto / minmax(0, 1fr);
    }
    main {
      grid-area: 3 / 1;
    }
    .desk main {
      overflow: visible;
    }
    nav,
    aside {
      width: auto;
      border-right: none;
      border-left: none;
      border-bottom: var(--stroke) solid var(--seam);
      max-height: 30dvh;
    }
    aside {
      grid-row: 4;
    }
  }
}
</style>
