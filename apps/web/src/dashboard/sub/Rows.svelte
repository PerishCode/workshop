<script lang="ts">
import type { Commandgroup } from "@workshop/client";
import { Grid, Stack, Text } from "@workshop/components";
import Row from "./Row.svelte";

let { items, onclick }: { items: Commandgroup[]; onclick?: (id: string) => void } = $props();
</script>

<Stack gap="0.25rem">
  <Grid template="minmax(170px, 1.35fr) 96px minmax(220px, 2.3fr) 74px 86px 124px 76px" gap="0.25rem"
    ><Text kind="label">Group</Text><Text kind="label">Status</Text><Text kind="label">Current Focus</Text
    ><Text kind="label">Tasks</Text><Text kind="label">Seats</Text><Text kind="label">Gate / Timer</Text
    ><Text kind="label">Updated</Text></Grid
  >
  {#each items as row (row.group_id ?? row.id)}
    <Row {row} {onclick} />
  {/each}
  {#if !items.length}
    <Text kind="muted">No workstreams.</Text>
  {/if}
</Stack>
