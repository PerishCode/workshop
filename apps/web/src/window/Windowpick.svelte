<script lang="ts">
import { Segment } from "@workshop/components";
import type { Dashboardwindow } from "@workshop/client";
import { windows } from "./kpi";

let {
  value = $bindable("24h"),
  change,
}: {
  value?: Dashboardwindow;
  change?: (next: Dashboardwindow) => void;
} = $props();

function pick(next?: string) {
  if (!next) return;
  value = next as Dashboardwindow;
  change?.(value);
}
</script>

<Segment label="Time window" options={windows} bind:value={() => value, pick} />
