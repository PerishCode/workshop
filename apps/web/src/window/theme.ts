import type { Dashtab, Grouptab, Theme } from "@workshop/client";
import type { Tone } from "@workshop/components";

const storagekey = "workshop.theme";
const dashtabkey = "workshop.dashboard.tab";
const grouptabkey = "workshop.group.tab";
const darkcolor = "#12100e";
const lightcolor = "#f5f2eb";
const lightquery = "(prefers-color-scheme: light)";

export { storagekey as STORAGE_KEY };

export function parsetheme(raw: unknown): Theme {
  if (raw === "system" || raw === "light" || raw === "dark") return raw;
  return "dark";
}

export function readtheme(): Theme {
  try {
    return parsetheme(globalThis.localStorage?.getItem(storagekey));
  } catch {
    return "dark";
  }
}

export function detectlight(): boolean {
  try {
    return Boolean(globalThis.matchMedia?.(lightquery)?.matches);
  } catch {
    return false;
  }
}

export function resolvetone(theme: Theme, preferslight?: boolean): Tone {
  if (theme === "system") return (preferslight ?? detectlight()) ? "light" : "dark";
  return theme;
}

export function applytheme(theme: Theme, preferslight?: boolean): Tone {
  const valid = parsetheme(theme);
  const tone = resolvetone(valid, preferslight);
  const color = tone === "light" ? lightcolor : darkcolor;
  try {
    globalThis.localStorage?.setItem(storagekey, valid);
  } catch {}
  const doc = globalThis.document;
  const root = doc?.documentElement;
  if (root) {
    if (root.dataset) {
      root.dataset.theme = tone;
      root.dataset.tone = tone;
    }
    if (root.style) {
      root.style.colorScheme = tone;
      root.style.backgroundColor = color;
    }
  }
  const meta = doc?.querySelector?.('meta[name="theme-color"]');
  meta?.setAttribute?.("content", color);
  return tone;
}

export function nexttheme(theme: Theme): Theme {
  if (theme === "dark") return "light";
  if (theme === "light") return "system";
  return "dark";
}

export function themelabel(theme: Theme): string {
  if (theme === "light") return "Light";
  if (theme === "system") return "System";
  return "Dark";
}

export function themeicon(theme: Theme): "moon" | "sun" | "system" {
  if (theme === "light") return "sun";
  if (theme === "system") return "system";
  return "moon";
}

export function watchlight(change: (light: boolean) => void): () => void {
  const query = globalThis.matchMedia?.(lightquery);
  if (!query) return () => {};
  change(Boolean(query.matches));
  const listener = (event: MediaQueryListEvent) => change(Boolean(event.matches));
  if (typeof query.addEventListener === "function") {
    query.addEventListener("change", listener);
    return () => query.removeEventListener("change", listener);
  }
  query.addListener?.(listener);
  return () => query.removeListener?.(listener);
}

export function parsedashtab(raw: unknown): Dashtab | undefined {
  if (raw === "overview" || raw === "telemetry" || raw === "operations" || raw === "governance") {
    return raw;
  }
  return undefined;
}

export function readdashtab(): Dashtab {
  try {
    return parsedashtab(globalThis.localStorage?.getItem(dashtabkey)) ?? "overview";
  } catch {
    return "overview";
  }
}

export function writedashtab(tab: Dashtab): void {
  try {
    globalThis.localStorage?.setItem(dashtabkey, tab);
  } catch {}
}

export function parsegrouptab(raw: unknown): Grouptab | undefined {
  if (raw === "metrics" || raw === "governance") return raw;
  return undefined;
}

export function readgrouptab(): Grouptab {
  try {
    return parsegrouptab(globalThis.localStorage?.getItem(grouptabkey)) ?? "metrics";
  } catch {
    return "metrics";
  }
}

export function writegrouptab(tab: Grouptab): void {
  try {
    globalThis.localStorage?.setItem(grouptabkey, tab);
  } catch {}
}
