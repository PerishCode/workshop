<script lang="ts">
import { Rule, Stack } from "@workshop/components";
import type { Group, Snapshot } from "@workshop/client";
import { active, groupretired } from "../../../lib/format";
import Childgroup from "./Childgroup.svelte";

let { data, group, open }: { data: Snapshot; group: Group; open: (id: string) => void } = $props();
let children = $derived(data.groups.filter((row) => row.parent_group_id === group.id));
let live = (child: Group) => data.agents.some((row) => row.group_id === child.id && active(row.turn_state));
let count = (child: Group) => data.agents.filter((row) => row.group_id === child.id && !row.retired_at).length;
</script>

<Rule
  label={`Sub-Groups (${children.filter((row) => !groupretired(row)).length} active · ${children.filter(groupretired).length} retired)`}
/>
<Stack gap="0.45rem">
  {#each children as child (child.id)}
    <Childgroup group={child} agents={count(child)} live={live(child)} open={() => open(child.id)} />
  {/each}
</Stack>
