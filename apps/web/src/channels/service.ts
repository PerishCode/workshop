import type {
  Channelmetric,
  Channeloverview,
  Channelrule,
  Channelstatus,
  Circuitmode,
  Dashboardwindow,
  Channeldraft,
} from "@workshop/client";
import type { Store } from "../lib/store";
import { demooverview, demorules, emptyoverview } from "./demo";
import { isunavailable, recountsummary } from "./metrics";

export interface Channelstate {
  status: "ready" | "unavailable" | "error";
  overview: Channeloverview;
  message?: string;
}

export interface Rulesresult {
  rules: Channelrule[];
  unavailable: boolean;
}
export async function loaddrafts(store: Store | undefined, id: string): Promise<Channeldraft[]> {
  if (!store?.api) return [];
  try {
    return await store.api.listChannelDrafts(id, { limit: 20 });
  } catch {
    return [];
  }
}

export async function loadoverview(store: Store | undefined, window: Dashboardwindow = "24h"): Promise<Channelstate> {
  if (!store?.api) {
    return { status: "ready", overview: demooverview(window) };
  }
  try {
    const overview = await store.api.channelOverview(window);
    return { status: "ready", overview };
  } catch (error) {
    if (isunavailable(error)) {
      return {
        status: "unavailable",
        overview: emptyoverview(window),
        message: "Channels overview endpoint is not available on this workshopd version.",
      };
    }
    return {
      status: "error",
      overview: emptyoverview(window),
      message: error instanceof Error ? error.message : String(error),
    };
  }
}

export async function loadrules(store: Store | undefined, id: string): Promise<Rulesresult> {
  if (!store?.api) {
    return { rules: demorules(id), unavailable: false };
  }
  try {
    const response = await store.api.channelRules(id);
    return { rules: response.rules ?? [], unavailable: false };
  } catch (error) {
    if (isunavailable(error)) return { rules: [], unavailable: true };
    return { rules: [], unavailable: false };
  }
}

export async function switchcircuit(
  store: Store | undefined,
  overview: Channeloverview,
  id: string,
  mode: Circuitmode,
): Promise<Channeloverview | null> {
  try {
    let floor: number | undefined;
    if (store?.api) {
      const updated = await store.api.updateChannelCircuit(id, { mode });
      floor = updated.config.quota_floor_pct;
    }
    const channels = overview.channels.map((row) =>
      row.id === id ? { ...row, circuit_mode: mode, quota_floor_pct: floor ?? row.quota_floor_pct } : row,
    );
    store?.notify(`Circuit mode set to ${mode}`);
    return { ...overview, channels };
  } catch (error) {
    store?.notify(error instanceof Error ? error.message : String(error), true);
    return null;
  }
}

export async function togglechannel(
  store: Store | undefined,
  overview: Channeloverview,
  channel: Channelmetric,
): Promise<Channeloverview | null> {
  const paused = channel.status === "paused";
  try {
    let status: Channelstatus = paused ? "connected" : "paused";
    let connected = paused;
    if (store?.api) {
      const response = paused ? await store.api.resumeChannel(channel.id) : await store.api.pauseChannel(channel.id);
      status = response.channel.status;
      connected = status === "connected";
    }
    const channels = overview.channels.map((row) => (row.id === channel.id ? { ...row, status, connected } : row));
    store?.notify(paused ? "Channel resumed" : "Channel paused");
    return { ...overview, summary: recountsummary(overview.summary, channels), channels };
  } catch (error) {
    store?.notify(error instanceof Error ? error.message : String(error), true);
    return null;
  }
}
