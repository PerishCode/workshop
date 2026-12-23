<script lang="ts">
import { Button, Line, Pick, Search, Stack } from "@workshop/components";
import type { Threadfilter } from "../mirror";
import * as mirror from "../mirror";
let {
  channeloptions = [],
  activeid,
  query = $bindable(""),
  tag = $bindable(""),
  filter,
  counts,
  onchannel,
  onfilter,
}: {
  channeloptions?: { value: string; label: string }[];
  activeid: string;
  query?: string;
  tag?: string;
  filter: Threadfilter;
  counts: Record<Threadfilter, number>;
  onchannel: (value: string) => void;
  onfilter?: (value: Threadfilter) => void;
} = $props();
</script>
<Stack gap="0.45rem">
  {#if channeloptions.length > 1}
    <Pick label="Channel" options={channeloptions} bind:value={() => activeid, onchannel} />
  {/if}
  <Search label="Thread search" placeholder="Search chats or #tags..." bind:value={query} />
  {#if tag}
    <Button size="sm" kind="secondary" label={`#${tag} ×`} onclick={() => (tag = "")} />
  {/if}
  <Line flow="fold" gap="0.25rem">
    {#each mirror.filteroptions as opt (opt.value)}
      <Button
        size="sm"
        kind={filter === opt.value ? "primary" : "secondary"}
        label={`${opt.label} (${counts[opt.value]})`}
        onclick={() => onfilter?.(opt.value)}
      />
    {/each}
  </Line>
</Stack>
