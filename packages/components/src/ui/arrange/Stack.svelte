<script lang="ts">
import type { Snippet } from "svelte";
import { bay } from "../../bone";

let { children, gap }: { children: Snippet; gap?: string } = $props();
</script>

<div {...bay("stack")} style:gap>{@render children()}</div>
