<script lang="ts">
import type { Snippet } from "svelte";

let {
  tone = "info",
  live = true,
  children,
}: {
  tone?: "info" | "ok" | "warn" | "danger" | "accent" | "neutral";
  live?: boolean;
  children: Snippet;
} = $props();
</script>

<div data-paint={tone} aria-live={!live ? "off" : tone === "warn" || tone === "danger" ? "assertive" : "polite"}>
  {@render children()}
</div>

<style>
@layer component {
  div {
    border-radius: var(--radius);
    padding: 0.45rem 0.75rem;
    font-size: var(--size);
    border: var(--stroke) solid color-mix(in srgb, currentColor 22%, var(--edge));
    border-inline-start: 3px solid currentColor;
  }
}
</style>
