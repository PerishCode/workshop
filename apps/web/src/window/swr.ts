import type { Dashboard, Dashboardwindow } from "@workshop/client";

const cache = new Map<string, Dashboard>();

export function key(groupid: string, window: Dashboardwindow = "all") {
  return groupid + "|" + window;
}

export function recall(groupid: string, window: Dashboardwindow = "all") {
  return cache.get(key(groupid, window)) ?? null;
}

export function remember(groupid: string, window: Dashboardwindow, value: Dashboard) {
  cache.set(key(groupid, window), value);
}

export function forget() {
  cache.clear();
}
