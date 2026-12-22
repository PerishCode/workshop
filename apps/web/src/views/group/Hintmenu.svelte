<script lang="ts">
import { Icon, Line, Menu, Tag, type Menuitem, type Sign } from "@workshop/components";
import type { Group, Hintcadence } from "@workshop/client";
import { isleader, liveness, snoozeremain } from "../../lib/format";
import type { Store } from "../../lib/store";

let { group, store }: { group: Group; store: Store } = $props();

const tiers: { value: Hintcadence; label: string; icon: Sign }[] = [
  { value: "15m", label: "15m", icon: "heartbeat" },
  { value: "30m", label: "30m", icon: "heartbeat" },
  { value: "1h", label: "1h", icon: "heartbeat" },
  { value: "2h", label: "2h", icon: "clock" },
  { value: "6h", label: "6h", icon: "clock" },
  { value: "24h", label: "24h", icon: "clock" },
  { value: "until_human", label: "Until human", icon: "pause" },
  { value: "off", label: "Off", icon: "off" },
];

let agents = $derived(store.data.agents.filter((item) => item.group_id === group.id && !item.retired_at));
let leader = $derived(agents.find(isleader));
let info = $derived(liveness(group, leader, agents, store.data.hint?.interval_mins ?? 30));
let snoozed = $derived(Boolean(snoozeremain(group)));

let items = $derived<Menuitem[]>(
  tiers.map((tier) => ({
    id: tier.value,
    label: tier.label,
    icon: tier.icon,
    selected: !snoozed && info.cadence === tier.value,
    onclick: () => void store.updateGroupHint(group, { cadence: tier.value }),
  })),
);
</script>

<Line gap="0.3rem">
  <Tag tone={info.tone} dot={info.dot} pulse={info.pulse}>
    {#if info.signal}
      <Icon name={info.signal} size={12} solid={info.solid} pulse={info.pulse} />
    {/if}
    {info.headerlabel}
  </Tag>
  <Menu label="Idle Hints" icon={info.signal ?? "clock"} size="sm" kind="ghost" {items} />
</Line>
