<script lang="ts">
import type { Snippet } from "svelte";

let {
  active = false,
  mark,
  onclick,
  children,
}: {
  active?: boolean;
  mark?: "neutral" | "accent" | "ok" | "warn" | "danger";
  onclick?: (event: MouseEvent) => void;
  children: Snippet;
} = $props();
</script>

<div class="row" class:active class:interactive={!!onclick} data-mark={mark}>
  {#if onclick}
    <button type="button" aria-pressed={active} {onclick}>{@render children()}</button>
  {:else}
    <div class="inner">{@render children()}</div>
  {/if}
</div>

<style>
@layer component {
  .row {
    position: relative;
    border-radius: var(--radius);
    border: var(--stroke) solid transparent;
    transition:
      background-color var(--motion),
      border-color var(--motion);
    min-width: 0;
  }
  .inner,
  button {
    display: grid;
    gap: 0.25rem;
    width: 100%;
    padding: 0.55rem 0.7rem;
    text-align: start;
    background: transparent;
    border: 0;
    color: var(--ink);
    font: inherit;
  }
  .interactive:not(.active):hover {
    background: var(--hover);
    border-color: var(--edge);
  }
  .active {
    background: var(--select);
    border-color: color-mix(in srgb, var(--accent) 36%, var(--edge));
  }
  .active::before,
  [data-mark]::before {
    content: "";
    position: absolute;
    inset: 0.35rem auto 0.35rem 0;
    width: 2px;
    border-radius: 0 var(--pill) var(--pill) 0;
    pointer-events: none;
  }
  [data-mark="ok"]::before {
    background: var(--ok);
  }
  [data-mark="warn"]::before {
    background: var(--warn);
  }
  [data-mark="danger"]::before {
    background: var(--danger);
  }
  [data-mark="accent"]::before {
    background: var(--accent);
  }
  [data-mark="neutral"]::before {
    background: var(--rim);
  }
  .active::before {
    background: var(--accent);
  }
  button:focus-visible {
    outline-offset: -2px;
  }
}
</style>
