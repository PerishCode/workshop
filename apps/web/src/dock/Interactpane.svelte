<script lang="ts">
import { Empty, Interact, Stack } from "@workshop/components";
import type { Group, Interaction, Task } from "@workshop/client";
import type { Store } from "../lib/store";
import { countdown, ishumantarget, provenanceof, schemadefault } from "./helpers";

let {
  store,
  items,
  groups,
  tasks = [],
  now,
  opengroup,
}: {
  store: Store;
  items: Interaction[];
  groups: Group[];
  tasks?: Task[];
  now: number;
  opengroup?: (groupid: string) => void;
} = $props();

let busyid = $state("");
let errors = $state<Record<string, string>>({});
let tasklist = $derived(tasks.length ? tasks : store.data.tasks);

async function send(id: string, task: Promise<boolean>) {
  busyid = id;
  const ok = await task;
  busyid = "";
  errors = { ...errors, [id]: ok ? "" : "Could not send the decision. Try again." };
}

function resolve(id: string, payload: Record<string, unknown>) {
  return send(id, store.resolveinteraction(id, payload));
}

function cancel(id: string) {
  return send(id, store.cancelinteraction(id));
}

function escalate(id: string) {
  return send(id, store.escalateinteraction(id));
}
</script>

{#if items.length}
  <Stack>
    {#each items as item (item.id)}
      {@const fallback = schemadefault(item.schema)}
      {@const base = provenanceof(item, groups, tasklist)}
      {@const groupid = base.groupid ?? item.source_group_id}
      {@const info = {
        ...base,
        groupid,
        interactionid: item.id,
        taskid: item.task_id ?? undefined,
      }}
      <Interact
        schema={item.schema}
        title={item.title}
        facts={item.facts}
        provenance={info}
        note={item.note ?? undefined}
        countdown={countdown(item.expires_at, now, item.on_timeout)}
        priority={item.priority}
        busy={busyid === item.id}
        error={errors[item.id] || undefined}
        defaultlabel={item.on_timeout === "adopt_default" ? "Adopt recommended" : "Use default"}
        onopengroup={opengroup && info.groupid ? () => opengroup(info.groupid!) : undefined}
        onadopt={Object.keys(fallback).length ? () => resolve(item.id, fallback) : undefined}
        onsubmit={(payload) => resolve(item.id, payload)}
        onescalate={item.route === "escalate" && !ishumantarget(item.target) ? () => escalate(item.id) : undefined}
        oncancel={() => cancel(item.id)}
      />
    {/each}
  </Stack>
{:else}
  <Empty icon="check" title="No pending decisions" hint="Agents will ask here when they need a human call." />
{/if}
