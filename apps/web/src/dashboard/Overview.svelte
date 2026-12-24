<script lang="ts">
import type { Dashboard, Dashboardwindow, Dashtab, Snapshot } from "@workshop/client";
import { Stack } from "@workshop/components";
import Channelpanel from "../channels/Channelpanel.svelte";
import type { Store } from "../lib/store";
import Alerts from "./Alerts.svelte";
import Initiatives from "./Initiatives.svelte";

let {
  store,
  data,
  dashboard,
  window = "24h",
  openagent,
  opengroup,
  openchannels,
  opentab,
}: {
  store?: Store;
  data: Snapshot;
  dashboard: Dashboard;
  window?: Dashboardwindow;
  openagent?: (groupid: string, agentid: string) => void;
  opengroup?: (id: string) => void;
  openchannels?: () => void;
  opentab?: (next: Dashtab) => void;
} = $props();
</script>

<Stack gap="0.9rem">
  <Alerts {data} {dashboard} {openagent} {opengroup} {opentab} />
  <Initiatives {store} {data} {dashboard} {opengroup} {opentab} />
  <Channelpanel {store} {window} {openchannels} />
</Stack>
