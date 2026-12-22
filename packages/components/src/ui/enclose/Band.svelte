<script lang="ts">
import type { Snippet } from "svelte";
import { Skin } from "../../bone";

let {
  skin = "surface",
  tone,
  compact = false,
  children,
}: {
  skin?: "ground" | "panel" | "surface" | "deck";
  tone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  compact?: boolean;
  children: Snippet;
} = $props();
</script>

<section {...Skin(skin)} data-paint={tone} class:compact class:marked={!!tone}>
  {@render children()}
</section>

<style>
@layer component {
  section {
    flex: none;
    padding: 0.875rem 1.25rem;
    border-bottom: var(--stroke) solid var(--seam);
    min-width: 0;
  }
  .compact {
    padding: 0.55rem 1.25rem;
  }
  .marked {
    border-inline-start: 2px solid currentColor;
    border-bottom-color: color-mix(in srgb, currentColor 18%, var(--seam));
  }
}
</style>
