<script lang="ts">
import type { Snippet } from "svelte";
import { Skin } from "../../bone";

let {
  label,
  skin = "ground",
  flow = "stack",
  head,
  foot,
  children,
}: {
  label?: string;
  skin?: "ground" | "panel" | "surface";
  flow?: "stack" | "column" | "fill";
  head?: Snippet;
  foot?: Snippet;
  children: Snippet;
} = $props();

let body: HTMLDivElement | null = null;

$effect(() => {
  const target = body;
  if (!target) return;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const scroll = () => {
    target.dataset.scrolling = "true";
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      delete target.dataset.scrolling;
      timer = undefined;
    }, 120);
  };
  target.addEventListener("scroll", scroll, { passive: true });
  return () => {
    target.removeEventListener("scroll", scroll);
    if (timer) clearTimeout(timer);
    delete target.dataset.scrolling;
  };
});
</script>

<section aria-label={label} {...Skin(skin)} class:column={flow === "column"} class:fill={flow === "fill"}>
  {#if head}
    <header>{@render head()}</header>
  {/if}
  <div class="body" bind:this={body}>{@render children()}</div>
  {#if foot}
    <footer>{@render foot()}</footer>
  {/if}
</section>

<style>
@layer component {
  section {
    flex: 1;
    width: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  header {
    flex: none;
    min-width: 0;
    padding: 0.6rem var(--pad);
    border-bottom: var(--stroke) solid var(--seam);
    background: var(--deck);
  }
  .body {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: var(--pad);
    padding-bottom: calc(var(--bar) + 1.5rem);
    display: grid;
    gap: var(--gap);
    align-content: start;
    grid-auto-rows: max-content;
    grid-template-columns: minmax(0, 1fr);
  }
  .column > .body {
    display: flex;
    flex-direction: column;
    gap: var(--gap);
  }
  .column > .body > :global(*) {
    flex-shrink: 0;
  }
  .fill > .body {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    min-width: 0;
    gap: 0;
    padding: 0;
    overflow: hidden;
  }
  :global([data-scrolling]) :global([data-chart]) :global(.canvas) {
    pointer-events: none;
  }
  footer {
    flex: none;
    padding: 0.6rem var(--pad);
    border-top: var(--stroke) solid var(--seam);
    background: var(--deck);
  }
}
</style>
