<script lang="ts">
import type { Snippet } from "svelte";

let {
  sidebar,
  aside,
  open = true,
  label = "Split workspace",
  children,
}: {
  sidebar?: Snippet;
  aside?: Snippet;
  open?: boolean;
  label?: string;
  children: Snippet;
} = $props();

let showaside = $derived(Boolean(aside) && open);
</script>

<div class="split" class:withside={Boolean(sidebar)} class:withaside={showaside} role="region" aria-label={label}>
  {#if sidebar}
    <aside class="side">{@render sidebar()}</aside>
  {/if}
  <div class="center">{@render children()}</div>
  {#if showaside && aside}
    <aside class="drawer">{@render aside()}</aside>
  {/if}
</div>

<style>
@layer component {
  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    width: 100%;
    height: 100%;
    min-height: 0;
    min-width: 0;
    flex: 1;
    background: var(--ground);
    overflow: hidden;
  }
  .split.withside {
    grid-template-columns: minmax(15rem, 18rem) minmax(0, 1fr);
  }
  .split.withaside {
    grid-template-columns: minmax(0, 1fr) minmax(17rem, 23rem);
  }
  .split.withside.withaside {
    grid-template-columns: minmax(15rem, 18rem) minmax(0, 1fr) minmax(17rem, 23rem);
  }
  .side,
  .center,
  .drawer {
    height: 100%;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .side {
    background: var(--panel);
    border-inline-end: var(--stroke) solid var(--seam);
  }
  .center {
    background: var(--ground);
  }
  .drawer {
    background: var(--panel);
    border-inline-start: var(--stroke) solid var(--seam);
  }
  @media (max-width: 68rem) {
    .split.withside.withaside {
      grid-template-columns: minmax(13rem, 16rem) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr) auto;
    }
    .drawer {
      grid-column: 1 / -1;
      height: auto;
      border-inline-start: 0;
      border-top: var(--stroke) solid var(--seam);
      max-height: 22rem;
    }
  }
  @media (max-width: 46rem) {
    .split,
    .split.withside,
    .split.withaside,
    .split.withside.withaside {
      grid-template-columns: minmax(0, 1fr);
    }
    .split.withside {
      grid-template-rows: auto minmax(0, 1fr);
    }
    .split.withaside {
      grid-template-rows: minmax(0, 1fr) auto;
    }
    .split.withside.withaside {
      grid-template-rows: auto minmax(0, 1fr) auto;
    }
    .side {
      height: auto;
      border-inline-end: 0;
      border-bottom: var(--stroke) solid var(--seam);
      max-height: 18rem;
    }
    .drawer {
      height: auto;
      max-height: 18rem;
    }
  }
}
</style>
