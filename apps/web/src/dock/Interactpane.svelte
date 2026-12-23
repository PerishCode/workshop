<script lang="ts">
import { Empty, Interact, Stack } from "@workshop/components";
import type { Group, Interaction, Task } from "@workshop/client";
import type { Store } from "../lib/store";
import { defer } from "./decide";
import { countdown, ishumantarget, provenanceof, schemadefault } from "./helpers";

let {
  store,
  items,
  groups,
  tasks = [],
  now,
  opengroup,
  oncontinue,
  onmaterial,
}: {
  store: Store;
  items: Interaction[];
  groups: Group[];
  tasks?: Task[];
  now: number;
  opengroup?: (groupid: string) => void;
  oncontinue?: (groupid: string, agentid: string) => void;
  onmaterial?: (materialid: string, interactionid: string) => void;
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

async function proceed(id: string) {
  busyid = id;
  const target = await defer(store, id);
  busyid = "";
  errors = { ...errors, [id]: target ? "" : "Could not continue in session. Try again." };
  if (target) oncontinue?.(target.group_id, target.agent_id);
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
      {@const matsummary = item.material_summary ?? undefined}
      {@const matid = item.material_id ?? matsummary?.id}
      <Interact
        schema={item.schema}
        title={item.title}
        facts={item.facts}
        provenance={info}
        material={matsummary}
        discuss={Boolean(item.discuss)}
        note={item.note ?? undefined}
        countdown={countdown(item.expires_at, now, item.on_timeout)}
        priority={item.priority}
        busy={busyid === item.id}
        error={errors[item.id] || undefined}
        defaultlabel={item.on_timeout === "adopt_default" ? "Adopt recommended" : "Use default"}
        onopengroup={opengroup && info.groupid ? () => opengroup(info.groupid!) : undefined}
        onmaterial={onmaterial && matid ? () => onmaterial(matid, item.id) : undefined}
        oncontinue={() => proceed(item.id)}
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
