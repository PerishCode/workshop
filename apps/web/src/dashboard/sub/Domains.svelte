<script lang="ts">
import { Line, Row, Stack, Text } from "@workshop/components";
import type { Commandgroup } from "@workshop/client";
import Rows from "./Rows.svelte";
let { items }: { items: Array<[string, Commandgroup[]]> } = $props();
let collapsed = $state<Record<string, boolean>>({});
function toggle(name: string) {
  collapsed[name] = !collapsed[name];
}
function summary(groups: Commandgroup[]) {
  return `${groups.length} active · ${groups.reduce((sum, row) => sum + (row.working_agents ?? 0), 0)} seats · ${groups.reduce((sum, row) => sum + (row.active_open_tasks ?? 0), 0)} open`;
}
</script>
{#each items as [name, groups] (name)}
  <Stack gap="0.25rem"
    ><Row onclick={() => toggle(name)}
      ><Line flow="fold" justify="space-between" gap="0.45rem"
        ><Text kind="label">{collapsed[name] ? "▸" : "▾"} {name}</Text><Text kind="muted">{summary(groups)}</Text></Line
      ></Row
    >{#if !collapsed[name]}
      <Rows items={groups} />
    {/if}</Stack
  >
{/each}
