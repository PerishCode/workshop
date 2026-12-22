import type { Interaction, WorkshopClient } from "@workshop/client";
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
