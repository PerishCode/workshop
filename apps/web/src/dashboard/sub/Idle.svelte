<script lang="ts">
import { Button } from "@workshop/components";

let { count, active, all, onclick }: { count: number; active: boolean; all: boolean; onclick: () => void } = $props();
</script>

{#if count && active}
  <Button size="sm" kind="ghost" label={all ? "Active" : `+${count} idle`} {onclick} />
{/if}
