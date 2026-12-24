<script lang="ts">
import type { Snippet } from "svelte";
import { Bay } from "../../bone";

let {
  columns = "auto",
  template,
  gap,
  children,
}: {
  columns?: number | "auto" | "auto-fit";
  template?: string;
  gap?: string;
  children: Snippet;
} = $props();

let fixed = $derived(typeof columns === "number" ? columns : 0);
let tracks = $derived(fixed ? undefined : "repeat(auto-fit, minmax(min(100%, 16rem), 1fr))");
</script>

<div class="cell">
  <div
    {...Bay("grid")}
    class="grid"
    class:fixed={fixed > 0}
    class:wide={fixed > 2}
    style:grid-template-columns={template ?? tracks}
    style:--cols={fixed || undefined}
    style:gap
  >
    {@render children()}
  </div>
</div>

<style>
@layer component {
  .cell {
    container-type: inline-size;
    min-width: 0;
  }
  .fixed {
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
  }
  @container (max-width: 58rem) {
    .fixed.wide {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  @container (max-width: 46rem) {
    .fixed {
      grid-template-columns: minmax(0, 1fr);
    }
  }
}
</style>
