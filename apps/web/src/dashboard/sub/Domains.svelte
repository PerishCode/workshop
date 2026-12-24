<script lang="ts">
import { Line, Stack, Text } from "@workshop/components";
import type { Commandgroup } from "@workshop/client";

let { items }: { items: Array<[string, Commandgroup[]]> } = $props();
</script>

{#each items as [name, groups] (name)}
  <Stack gap="0.25rem">
    <Line flow="fold" justify="space-between" gap="0.45rem"
      ><Text kind="label">{name}</Text
      ><Text kind="muted"
        >{groups.length} active · {groups.reduce((sum, row) => sum + (row.working_agents ?? 0), 0)} seats ·
        {groups.reduce((sum, row) => sum + (row.active_open_tasks ?? 0), 0)} open</Text
      ></Line
    >
    <Text kind="muted">{groups.map((row) => row.title).join(" · ")}</Text>
  </Stack>
{/each}
