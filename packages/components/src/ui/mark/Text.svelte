<script lang="ts">
import type { Snippet } from "svelte";

let {
  kind = "body",
  as,
  block,
  clamp = false,
  nowrap = false,
  title,
  children,
}: {
  kind?: "body" | "heading" | "title" | "lead" | "label" | "metric" | "muted" | "mono";
  as?: string;
  block?: boolean;
  clamp?: boolean;
  nowrap?: boolean;
  title?: string;
  children: Snippet;
} = $props();

let tag = $derived(as ?? (kind === "heading" ? "h2" : kind === "title" ? "h1" : "span"));
</script>

<svelte:element
  this={tag}
  class={[kind, clamp && "clamp", nowrap && "nowrap"]}
  {title}
  style:display={block === undefined ? null : block ? "block" : "inline"}
>
  {@render children()}
</svelte:element>

<style>
@layer component {
  .clamp {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .nowrap {
    white-space: nowrap;
    flex-shrink: 0;
  }
  .title {
    font-family: var(--display);
    font-size: var(--large);
    font-weight: 600;
    letter-spacing: -0.015em;
    margin: 0;
    line-height: 1.25;
  }
  .heading {
    font-family: var(--font);
    font-size: 0.9rem;
    font-weight: 600;
    letter-spacing: -0.012em;
    color: var(--bright);
    margin: 0;
    line-height: 1.3;
  }
  .lead {
    font-family: var(--display);
    font-size: 0.85rem;
    color: var(--muted);
    line-height: 1.45;
  }
  .label {
    font-size: var(--small);
    font-weight: 700;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .metric {
    font-family: var(--mono);
    font-size: 1.32rem;
    font-weight: 700;
    line-height: 1.15;
    letter-spacing: -0.025em;
    color: var(--bright);
    font-variant-numeric: tabular-nums;
  }
  .muted {
    font-size: var(--small);
    color: var(--muted);
  }
  .mono {
    font-size: var(--size);
    font-family: var(--mono);
    letter-spacing: -0.015em;
  }
}
</style>
