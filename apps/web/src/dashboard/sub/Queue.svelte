<script lang="ts">
import type { Dispatch, Wakealarm } from "@workshop/client";
import { Button, Card, Line, Tag, Text } from "@workshop/components";
import { clock } from "../../lib/format";

let {
  dispatches,
  alarms,
  deliver,
  wake,
}: {
  dispatches: Dispatch[];
  alarms: Wakealarm[];
  deliver: (item: Dispatch, action: "deliver" | "cancel") => void;
  wake: (groupid: string, wakeid: string) => void;
} = $props();
</script>

{#each dispatches as item (item.id)}
  <Card compact
    ><Line flow="fold" justify="space-between" gap="0.45rem"
      ><Tag>{item.trigger}</Tag><Text clamp>{item.summary}</Text><Button
        size="sm"
        kind="ghost"
        label="Deliver"
        onclick={() => deliver(item, "deliver")}
      /><Button size="sm" kind="ghost" label="Cancel" onclick={() => deliver(item, "cancel")} /></Line
    ></Card
  >
{/each}
{#each alarms as alarm (alarm.id)}
  <Card compact
    ><Line flow="fold" justify="space-between" gap="0.45rem"
      ><Tag tone="accent">⏰ {clock(alarm.wake_at)}</Tag><Text clamp>{alarm.note}</Text><Button
        size="sm"
        kind="ghost"
        label="Cancel"
        onclick={() => wake(alarm.group_id, alarm.id)}
      /></Line
    ></Card
  >
{/each}
{#if !dispatches.length && !alarms.length}
  <Text kind="muted">No queued dispatches or timers.</Text>
{/if}
