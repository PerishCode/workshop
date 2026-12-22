<script lang="ts">
import type { Snippet } from "svelte";
import { Skin } from "../../bone";

let {
  tone,
  mark,
  label,
  active = false,
  compact = false,
  onclick,
  actions,
  children,
}: {
  tone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  mark?: "neutral" | "accent" | "ok" | "warn" | "danger";
  label?: string;
  active?: boolean;
  compact?: boolean;
  onclick?: (event: MouseEvent) => void;
  actions?: Snippet;
  children: Snippet;
} = $props();
</script>

<article
  {...Skin("surface")}
  data-paint={tone}
  data-mark={mark}
  class:active
  class:compact
  class:interactive={!!onclick}
>
  {#if onclick}
    <button type="button" class="hit" aria-label={label ?? "Select"} aria-pressed={active} {onclick}></button>
  {/if}
  <div class="body">{@render children()}</div>
  {#if actions}
    <div class="actions">{@render actions()}</div>
  {/if}
</article>

<style>
@layer component {
  article {
    position: relative;
    overflow: hidden;
    display: grid;
    gap: 0.45rem;
    border: var(--stroke) solid var(--edge);
    border-radius: var(--radius);
    padding: 0.7rem var(--pad);
    box-shadow:
      inset 0 1px 0 var(--sheen),
      var(--lift);
    transition:
      border-color var(--motion),
      background-color var(--motion),
      box-shadow var(--motion);
  }
  .compact {
    padding: 0.55rem 0.7rem;
    gap: 0.35rem;
  }
  .body {
    display: grid;
    gap: inherit;
    min-width: 0;
  }
  .actions {
    position: relative;
    z-index: var(--zabove);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
  }
  .body :global(:is(button, a, input, select, textarea)) {
    position: relative;
    z-index: var(--zabove);
  }
  .hit {
    position: absolute;
    inset: 0;
    z-index: var(--zbase);
    width: 100%;
    height: 100%;
    padding: 0;
    margin: 0;
    border: 0;
    border-radius: inherit;
    background: transparent;
  }
  .hit:focus-visible {
    outline-offset: -2px;
  }
  .interactive:not(.active):hover {
    border-color: var(--rim);
    background: var(--hover);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--lift);
  }
  .active {
    background: var(--select);
    border-color: color-mix(in srgb, var(--accent) 44%, var(--edge));
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--lift);
  }
  .active::before,
  [data-mark]::before {
    content: "";
    position: absolute;
    inset: 0 auto 0 0;
    width: 2px;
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
  [data-mark],
  .active {
    padding-inline-start: calc(var(--pad) + 2px);
  }
  .compact[data-mark],
  .compact.active {
    padding-inline-start: calc(0.7rem + 2px);
  }
}
</style>
