<script lang="ts">
import { Line, Note, Stack, Tag, Text } from "@workshop/components";
import type { Group } from "@workshop/client";
import { datetime, groupretired } from "../../lib/format";

let { group }: { group: Group } = $props();
let retired = $derived(groupretired(group));
</script>

{#snippet body()}
  <Stack gap="0.2rem">
    <Line flow="fold" gap="0.4rem">
      <Tag tone="warn">Retired</Tag>
      <Text>Read-only group</Text>
      {#if group.retired_at}
        <Text kind="muted">{datetime(group.retired_at)}</Text>
      {/if}
    </Line>
    {#if group.retire_reason}
      <Text kind="muted" block>{group.retire_reason}</Text>
    {/if}
  </Stack>
{/snippet}

{#if retired}
  <Note tone="warn">{@render body()}</Note>
{/if}
