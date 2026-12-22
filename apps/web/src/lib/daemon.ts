import type { Daemonstatus, WorkshopClient } from "@workshop/client";

export type Upgrademode = boolean | "hot" | "graceful" | "force" | "idle";

export interface Reconnect {
  upgraded: boolean;
  reload: boolean;
}

export async function reconnect(
  api: WorkshopClient,
  previous?: Daemonstatus,
  refresh?: () => Promise<void> | void,
  notify?: (message: string, error?: boolean) => void,
  apply?: (daemon: Daemonstatus) => void,
): Promise<Reconnect> {
  const latest = await api.health();
  if (previous?.boot_id && latest.boot_id && latest.boot_id !== previous.boot_id) {
    const reload = Boolean(
      previous.web_changed ||
        (previous.web_version && latest.web_version && previous.web_version !== latest.web_version),
    );
    await refresh?.();
    notify?.("workshopd upgraded in place and resumed");
    return { upgraded: true, reload };
  }
  apply?.(latest);
  return { upgraded: false, reload: false };
}

export function upgradeplan(mode: Upgrademode = false) {
  if (mode === true || mode === "force") {
    return {
      label: "Force upgrade triggered",
      body: { force: true },
      state: "restarting" as const,
    };
  }
  if (mode === "hot") {
    return {
      label: "Hot upgrade triggered",
      body: { force: false },
      state: "restarting" as const,
    };
  }
  if (mode === "idle") {
    return {
      label: "Upgrade queued for idle",
      body: { force: false, when_idle: true },
      state: "queued" as const,
    };
  }
  return {
    label: "Graceful upgrade triggered",
    body: { force: false },
    state: "draining" as const,
  };
}

export function daemonnote(latest: Daemonstatus) {
  if (latest.upgrade_available) return "Update available.";
  if (latest.web_changed) return "Web bundle updated; reload to apply.";
  return "Up to date.";
}
