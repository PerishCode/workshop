<script lang="ts">
import { Button } from "@workshop/components";

let { visible, loading, onclick }: { visible: boolean; loading: boolean; onclick: () => void } = $props();
</script>

{#if visible}
  <Button size="sm" kind="ghost" label={loading ? "Refreshing" : "Refresh"} disabled={loading} {onclick} />
{/if}
