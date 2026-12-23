<script lang="ts">
import type { Snippet } from "svelte";
import Icon from "./Icon.svelte";

let {
  label,
  badge,
  tone = "neutral",
  open = $bindable(false),
  children,
}: {
  label: string;
  badge?: string;
  tone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  open?: boolean;
  children: Snippet;
} = $props();
</script>

<div class="fold" class:open>
  <button type="button" class="toggle" aria-expanded={open} onclick={() => (open = !open)}>
    <span class="chev"><Icon name="chevron" size={12} /></span>
    <span class="text">{label}</span>
    {#if badge}
      <span class="badge" data-paint={tone}>{badge}</span>
    {/if}
  </button>
  {#if open}
    <div class="panel">{@render children()}</div>
  {/if}
</div>

<style>
@layer component {
  .fold {
    display: grid;
    gap: 0.35rem;
    min-width: 0;
  }
  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    justify-self: start;
    padding: 0.2rem 0.5rem;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--edge);
    background: var(--code);
    color: var(--muted);
    font-size: var(--small);
    font-weight: 600;
  }
  .toggle:hover {
    color: var(--ink);
    border-color: var(--rim);
    background: var(--hover);
  }
  .chev {
    display: inline-flex;
    transition: transform var(--motion);
  }
  .open .chev {
    transform: rotate(90deg);
  }
  .text {
    white-space: nowrap;
  }
  .badge {
    padding: 0 0.38rem;
    border-radius: var(--pill);
    font-family: var(--mono);
    font-size: var(--small);
    border: var(--stroke) solid var(--edge);
  }
  .panel {
    display: grid;
    gap: 0.35rem;
    padding-inline-start: 0.65rem;
    border-inline-start: 2px solid var(--edge);
    min-width: 0;
  }
}
</style>
