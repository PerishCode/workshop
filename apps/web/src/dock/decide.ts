import type { Interaction, Jumptarget, WorkshopClient } from "@workshop/client";
import type { Store } from "../lib/store";

type Live = (api: WorkshopClient) => Promise<Interaction>;
type Demo = (row: Interaction) => Interaction;
type Plan = readonly [string, Live, Demo];

function settle(item: Interaction, payload: Record<string, unknown>, note?: string): Interaction {
  const redacted = { ...payload };
  for (const [key, prop] of Object.entries(item.schema.properties)) {
    if (prop.writeOnly || prop.format === "secret") redacted[key] = "[REDACTED]";
  }
  const stamp = new Date().toISOString();
  return {
    ...item,
    status: "resolved",
    redacted_payload: redacted,
    note: note ?? item.note ?? null,
    resolved_by: "hanyuanxi",
    updated_at: stamp,
    resolved_at: stamp,
  };
}

function close(item: Interaction, status: "escalated" | "cancelled", note?: string): Interaction {
  return { ...item, status, note: note ?? item.note ?? null, updated_at: new Date().toISOString() };
}

export function decide(store: Store, id: string, label: string, live: Live, demo: Demo) {
  const row = store.data.interactions.find((item) => item.id === id);
  if (!row) return Promise.resolve(false);
  return store.run(
    label,
    live,
    () => demo(row),
    (data) => store.change({ type: "interaction_changed", data }),
  );
}

export function resolution(id: string, payload: Record<string, unknown>, note?: string): Plan {
  return ["Decision sent", (api) => api.resolveInteraction(id, payload, note), (row) => settle(row, payload, note)];
}

export function escalation(id: string, note?: string): Plan {
  return ["Decision escalated", (api) => api.escalateInteraction(id, note), (row) => close(row, "escalated", note)];
}

export function cancellation(id: string): Plan {
  return ["Decision cancelled", (api) => api.cancelInteraction(id), (row) => close(row, "cancelled")];
}

function deferred(item: Interaction, note?: string): Interaction {
  return {
    ...item,
    status: "deferred_to_session",
    note: note ?? item.note ?? null,
    updated_at: new Date().toISOString(),
  };
}

export function demotarget(store: Store, item: Interaction): Jumptarget | null {
  const active = store.data.agents.filter((agent) => !agent.retired_at);
  const pool = active.filter((agent) => agent.group_id === item.source_group_id);
  const members = pool.length ? pool : active;
  const leader = members.find((agent) => agent.tags.includes("system:leader")) ?? members[0];
  return leader ? { group_id: leader.group_id, agent_id: leader.id } : null;
}

export async function defer(store: Store, id: string, note?: string): Promise<Jumptarget | null> {
  const row = store.data.interactions.find((item) => item.id === id);
  if (!row) return null;
  try {
    const result = store.api
      ? await store.api.deferInteraction(id, note)
      : { interaction: deferred(row, note), jump_target: demotarget(store, row) };
    store.change({ type: "interaction_changed", data: result.interaction });
    store.notify("Moved to session");
    return result.jump_target;
  } catch (error) {
    store.notify(error instanceof Error ? error.message : String(error), true);
    return null;
  }
}
