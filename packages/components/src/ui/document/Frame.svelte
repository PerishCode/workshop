<script lang="ts">
import type { Snippet } from "svelte";
import { measure } from "../../bone";

let {
  mode = "page",
  children,
}: {
  mode?: "page" | "desk";
  children: Snippet;
} = $props();
</script>

<div class:desk={mode === "desk"} style:max-width={mode === "page" ? measure : null}>
  {@render children()}
</div>

<style>
@layer component {
  div {
    margin: 0 auto;
    padding: 1.2rem 1.6rem;
    container-type: inline-size;
    min-width: 0;
  }
  .desk {
    margin: 0;
    width: 100%;
    height: 100%;
    min-height: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  @media (max-width: 60rem) {
    div:not(.desk) {
      padding: 1rem;
    }
  }
}
</style>
