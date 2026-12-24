<script lang="ts">
import type { Dashboard } from "@workshop/client";
import { Panel } from "@workshop/chart";
import { Stack, Tag, Text } from "@workshop/components";
import { percent, tokens } from "../../lib/format";
import { billable, originrows, relaypct, rolesplit, share, type Splitmetric } from "../telemetry";

let { dashboard }: { dashboard: Dashboard } = $props();
let split = $derived(rolesplit(dashboard));
let origins = $derived(originrows(dashboard));
let origintotal = $derived(origins.reduce((sum, row) => sum + billable(row), 0));
let splititems = $derived(
  split
    ? [
        { label: "Turns", values: split.turns },
        { label: "Billable Tokens", values: split.billable },
        { label: "Exact Quota Units", values: split.quota },
      ]
    : [],
);
</script>

<Panel
  span={7}
  title="Coordination vs Execution"
  subtitle="Turns, billable tokens and exact quota units"
  badge={split ? "3 metrics" : "Unavailable"}
>
  {#if split}
    <Stack gap="0.4rem">
      {#each splititems as item, index (item.label + "-" + index)}
        {@const values: Splitmetric = item.values}
        {@const summary = `${item.label} · C ${percent(values.coordinationpct / 100)} · E ${percent(values.executionpct / 100)}`}
        <Text>{summary}</Text>
      {/each}
    </Stack>
  {:else}
    <Text kind="muted">Coordination and execution telemetry is unavailable for this daemon.</Text>
  {/if}
</Panel>
<Panel
  span={5}
  title="Coordination Trigger Origin"
  subtitle="Low-tool relay share by trigger source"
  badge={origins.length + " origins"}
>
  {#if origins.length}
    <Stack gap="0.25rem">
      {#each origins as row, index (row.key + "-" + index)}
        <Text>{row.label}</Text>
        <Tag>{row.turns} turns</Tag>
        <Tag>{tokens(billable(row))} · {percent(share(billable(row), origintotal) / 100)}</Tag>
        <Tag tone={relaypct(row) >= 50 ? "warn" : "neutral"}>0/1-tool {percent(relaypct(row) / 100)}</Tag>
      {/each}
    </Stack>
  {:else}
    <Text kind="muted">Trigger-origin telemetry is unavailable for this daemon.</Text>
  {/if}
</Panel>
