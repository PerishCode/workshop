import type { Daemonstatus, WorkshopClient } from "@workshop/client";
import { getrecorder } from "../recorder";

export type Upgrademode = boolean | "hot" | "graceful" | "force" | "idle";

export interface Reconnect {
  upgraded: boolean;
  reload: boolean;
}

export const reloadkey = "workshop.reload.guard";
export const reloadcooldown = 60000;

interface Reloadstate {
  key: string;
  at: number;
  count: number;
}

let memoryguard: Reloadstate | null = null;

function readguard(storage?: Storage): Reloadstate | null {
  try {
    const raw = (storage ?? globalThis.sessionStorage)?.getItem(reloadkey);
    if (!raw) return memoryguard;
    const parsed = JSON.parse(raw) as Partial<Reloadstate>;
    if (typeof parsed.key === "string" && typeof parsed.at === "number" && typeof parsed.count === "number") {
      return { key: parsed.key, at: parsed.at, count: parsed.count };
    }
    return memoryguard;
  } catch {
    return memoryguard;
  }
}

function writeguard(state: Reloadstate, storage?: Storage): void {
  memoryguard = state;
  try {
    (storage ?? globalThis.sessionStorage)?.setItem(reloadkey, JSON.stringify(state));
  } catch {
    void 0;
  }
}

export function clearreload(): void {
  memoryguard = null;
  try {
    globalThis.sessionStorage?.removeItem(reloadkey);
  } catch {
    void 0;
  }
}

export function guardreload(
  target?: string,
  options: { storage?: Storage; now?: number; cooldown?: number; limit?: number } = {},
): boolean {
  const key = (target || "chunk").slice(0, 64);
  const now = options.now ?? Date.now();
  const cooldown = options.cooldown ?? reloadcooldown;
  const limit = options.limit ?? 2;
  const prev = readguard(options.storage);
  if (prev && now - prev.at < cooldown) {
    if (prev.key === key) return false;
    if (prev.count >= limit) return false;
    writeguard({ key, at: now, count: prev.count + 1 }, options.storage);
    return true;
  }
  writeguard({ key, at: now, count: 1 }, options.storage);
  return true;
}

export function safereload(
  target?: string,
  options: { storage?: Storage; now?: number; cooldown?: number; reload?: () => void } = {},
): boolean {
  const allowed = guardreload(target, options);
  const rec = getrecorder();
  if (!allowed) {
    rec?.record("reload", { "web_version": target, detail: "reload_blocked_loop_guard" });
    return false;
  }
  rec?.record("reload", { "web_version": target, detail: `reload:${target || "chunk"}` });
  void rec?.flush(true);
  const run = options.reload ?? (() => globalThis.location?.reload?.());
  run();
  return true;
}

export function singleflight<T>(task: () => Promise<T>): () => Promise<T> {
  let inflight: Promise<T> | null = null;
  return () => {
    if (inflight) return inflight;
    let started: Promise<T>;
    try {
      started = Promise.resolve(task());
    } catch (error) {
      return Promise.reject(error);
    }
    const next = started.finally(() => {
      if (inflight === next) inflight = null;
    });
    inflight = next;
    return next;
  };
}

export function syncconnect() {
  let inflight: Promise<void> | null = null;
  return (
    api: WorkshopClient,
    previous: Daemonstatus | undefined,
    refresh: () => Promise<void>,
    notify: (message: string, error?: boolean) => void,
    apply: (daemon: Daemonstatus) => void,
    onreload: () => void,
  ): Promise<void> => {
    if (inflight) return inflight;
    const task = reconnect(api, previous, refresh, notify, apply)
      .then((result) => {
        if (result.reload) onreload();
      })
      .catch(() => {})
      .finally(() => {
        if (inflight === task) inflight = null;
      });
    inflight = task;
    return task;
  };
}

export async function reconnect(
  api: WorkshopClient,
  previous?: Daemonstatus,
  refresh?: () => Promise<void> | void,
  notify?: (message: string, error?: boolean) => void,
  apply?: (daemon: Daemonstatus) => void,
): Promise<Reconnect> {
  const latest = await api.health();
  const rec = getrecorder();
  const webdiff = Boolean(previous?.web_version && latest.web_version && previous.web_version !== latest.web_version);
  if (webdiff || (!previous?.web_changed && latest.web_changed)) {
    rec?.record("web_change", {
      "boot_id": latest.boot_id,
      "web_version": latest.web_version ?? undefined,
      detail: `${previous?.web_version ?? "none"}->${latest.web_version ?? "none"}`,
    });
  }
  if (previous?.boot_id && latest.boot_id && latest.boot_id !== previous.boot_id) {
    const reload = Boolean(previous.web_changed || webdiff);
    rec?.record("boot_change", {
      "boot_id": latest.boot_id,
      "web_version": latest.web_version ?? undefined,
      detail: `${previous.boot_id}->${latest.boot_id}`,
    });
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
