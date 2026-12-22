<script lang="ts">
import type { Snippet } from "svelte";

let {
  gap,
  rowheight,
  children,
}: {
  gap?: string;
  rowheight?: string;
  children: Snippet;
} = $props();
</script>

<div class="dashgrid" data-dashgrid style:--grid-gap={gap} style:--grid-row={rowheight}>
  <div class="tracks">
    {@render children()}
  </div>
</div>

<style>
@layer component {
  .dashgrid {
    container-type: inline-size;
    container-name: dashgrid;
    min-width: 0;
  }
  .tracks {
    display: grid;
    grid-template-columns: repeat(12, minmax(0, 1fr));
    grid-auto-rows: minmax(var(--grid-row, auto), auto);
    gap: var(--grid-gap, var(--gap, 0.75rem));
    align-items: stretch;
  }
  @container dashgrid (max-width: 64rem) {
    .tracks {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @container dashgrid (max-width: 44rem) {
    .tracks {
      grid-template-columns: minmax(0, 1fr);
    }
  }
}
</style>
