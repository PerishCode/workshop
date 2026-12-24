<script lang="ts">
import { Text } from "@workshop/components";
import Decision from "./Decision.svelte";

type Item = { group_id: string; group_title?: string; summary: string; created_at: string; kind?: string };
let { items, onclick }: { items: Item[]; onclick?: (id: string) => void } = $props();
</script>

{#each items as row (row.group_id + row.created_at + row.summary)}
  <Decision
    groupid={row.group_id}
    group={row.group_title}
    summary={row.summary}
    created={row.created_at}
    kind={row.kind}
    {onclick}
  />
{:else}
  <Text kind="muted">No pending decisions.</Text>
{/each}
