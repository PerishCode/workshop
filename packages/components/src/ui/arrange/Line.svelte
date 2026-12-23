<script lang="ts">
import type { Snippet } from "svelte";
import { Bay } from "../../bone";

let {
  flow = "inline",
  gap,
  justify,
  shrink,
  children,
}: {
  flow?: "inline" | "fold";
  gap?: string;
  justify?: "start" | "center" | "end" | "space-between";
  shrink?: boolean;
  children: Snippet;
} = $props();
</script>

<div
  {...Bay("line")}
  style:flex-wrap={flow === "fold" ? "wrap" : "nowrap"}
  style:gap
  style:justify-content={justify}
  style:flex-shrink={shrink === false ? 0 : null}
>
  {@render children()}
</div>
