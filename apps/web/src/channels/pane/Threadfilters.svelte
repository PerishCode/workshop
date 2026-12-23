<script lang="ts">
import { Pick, Search, Segment, Stack } from "@workshop/components";
import type { Chattype } from "../mirror";
let {
  channeloptions = [],
  activeid,
  query = $bindable(""),
  panel = "p2p",
  counts,
  onchannel,
  onpanel,
}: {
  channeloptions?: { value: string; label: string }[];
  activeid: string;
  query?: string;
  panel: Chattype;
  counts: Record<Chattype, number>;
  onchannel: (value: string) => void;
  onpanel?: (value: Chattype) => void;
} = $props();
let options = $derived([
  { label: "账号", value: "p2p", count: counts.p2p },
  { label: "群聊", value: "group", count: counts.group },
]);
</script>
<Stack gap="0.45rem">
  {#if channeloptions.length > 1}
    <Pick label="通道" options={channeloptions} bind:value={() => activeid, onchannel} />
  {/if}
  <Segment label="会话分组" mode="tabs" {options} bind:value={() => panel, (next) => onpanel?.(next as Chattype)} />
  <Search label="搜索会话" placeholder="搜索姓名、昵称、标签、职责、群用途..." bind:value={query} />
</Stack>
