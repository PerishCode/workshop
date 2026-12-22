import { solid } from "./solid";
import type { Option, Theme, Tone } from "./types";

const defaults: Omit<Theme, "grid" | "palette"> = {
  ink: "rgb(244, 234, 217)",
  muted: "rgb(181, 164, 143)",
  edge: "rgb(50, 43, 36)",
  rim: "rgb(90, 78, 66)",
  surface: "rgb(30, 26, 22)",
  panel: "rgb(23, 20, 17)",
  accent: "rgb(235, 138, 68)",
  ok: "rgb(110, 196, 158)",
  warn: "rgb(242, 190, 99)",
  danger: "rgb(242, 132, 125)",
  font: "-apple-system, BlinkMacSystemFont, sans-serif",
  mono: "ui-monospace, Menlo, Consolas, monospace",
};

const tokenmap: Record<string, keyof Omit<Theme, "grid" | "palette">> = {
  "--ink": "ink",
  "--muted": "muted",
  "--edge": "edge",
  "--rim": "rim",
  "--surface": "surface",
  "--panel": "panel",
  "--accent": "accent",
  "--ok": "ok",
  "--warn": "warn",
  "--danger": "danger",
};

const varpattern = /^var\((--[a-z]+)\)$/;

export function tonetoken(tone?: Tone): string {
  if (tone === "accent") return "var(--accent)";
  if (tone === "ok") return "var(--ok)";
  if (tone === "warn") return "var(--warn)";
  if (tone === "danger") return "var(--danger)";
  return "var(--muted)";
}

export function tonecolor(theme: Theme, tone?: Tone): string {
  if (tone === "accent") return theme.accent;
  if (tone === "ok") return theme.ok;
  if (tone === "warn") return theme.warn;
  if (tone === "danger") return theme.danger;
  return theme.muted;
}

export function tint(color: string, alpha: number): string {
  const clean = color.trim();
  if (clean.startsWith("#")) {
    const raw = clean.slice(1);
    const full = raw.length === 3 || raw.length === 4 ? [...raw].map((ch) => ch + ch).join("") : raw;
    if (full.length >= 6) {
      const r = Number.parseInt(full.slice(0, 2), 16);
      const g = Number.parseInt(full.slice(2, 4), 16);
      const b = Number.parseInt(full.slice(4, 6), 16);
      if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return `rgba(${r}, ${g}, ${b}, ${alpha})`;
    }
  }
  if (clean.startsWith("rgb")) {
    const parts = clean.match(/\d+/g);
    if (parts && parts.length >= 3) return `rgba(${parts[0]}, ${parts[1]}, ${parts[2]}, ${alpha})`;
  }
  return clean;
}

function prop(style: CSSStyleDeclaration | null, name: string, fallback: string): string {
  const value = style?.getPropertyValue(name).trim();
  return value || fallback;
}

export function readtheme(target?: Element | null): Theme {
  const node = target ?? globalThis.document?.documentElement ?? null;
  const style = node && typeof globalThis.getComputedStyle === "function" ? globalThis.getComputedStyle(node) : null;
  const ink = prop(style, "--ink", defaults.ink);
  const muted = prop(style, "--muted", defaults.muted);
  const surface = prop(style, "--surface", defaults.surface);
  const edge = solid(prop(style, "--edge", defaults.edge), surface);
  const rim = solid(prop(style, "--rim", defaults.rim), surface);
  const panel = prop(style, "--panel", defaults.panel);
  const accent = prop(style, "--accent", defaults.accent);
  const ok = prop(style, "--ok", defaults.ok);
  const warn = prop(style, "--warn", defaults.warn);
  const danger = prop(style, "--danger", defaults.danger);
  const font = prop(style, "--font", defaults.font);
  const mono = prop(style, "--mono", defaults.mono);
  const grid = tint(edge, 0.42);
  const palette = [accent, ok, warn, danger, muted, tint(accent, 0.65), tint(ok, 0.65), rim];
  return { ink, muted, edge, rim, grid, surface, panel, accent, ok, warn, danger, font, mono, palette };
}

export function observe(target: Element, onchange: (theme: Theme) => void): () => void {
  const cleanups: (() => void)[] = [];
  if (typeof MutationObserver === "function") {
    const observer = new MutationObserver(() => onchange(readtheme(target)));
    const root = target.ownerDocument?.documentElement;
    const host = target.closest("[data-tone], [data-system]");
    const opts = { attributes: true, attributeFilter: ["data-tone", "data-system", "class", "style"] };
    if (root) observer.observe(root, opts);
    if (host && host !== root) observer.observe(host, opts);
    cleanups.push(() => observer.disconnect());
  }
  if (typeof globalThis.matchMedia === "function") {
    const media = globalThis.matchMedia("(prefers-color-scheme: dark)");
    const listener = () => onchange(readtheme(target));
    if (typeof media.addEventListener === "function") {
      media.addEventListener("change", listener);
      cleanups.push(() => media.removeEventListener("change", listener));
    }
  }
  return () => {
    for (const stop of cleanups) stop();
  };
}

export function resolvecolor(value: unknown, theme: Theme): unknown {
  if (typeof value !== "string") return value;
  const hit = varpattern.exec(value.trim());
  if (!hit) return value;
  const key = tokenmap[hit[1]];
  return key ? theme[key] : theme.accent;
}

function record(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function patchstyle(style: unknown, theme: Theme): unknown {
  if (!record(style)) return style;
  return { ...style, color: resolvecolor(style.color, theme) };
}

function patchdatum(datum: unknown, theme: Theme): unknown {
  if (!record(datum)) return datum;
  if (!("itemStyle" in datum)) return datum;
  return { ...datum, itemStyle: patchstyle(datum.itemStyle, theme) };
}

function patchseries(entry: unknown, theme: Theme): unknown {
  if (!record(entry)) return entry;
  const next: Record<string, unknown> = { ...entry };
  if ("itemStyle" in next) next.itemStyle = patchstyle(next.itemStyle, theme);
  if ("lineStyle" in next) next.lineStyle = patchstyle(next.lineStyle, theme);
  if ("areaStyle" in next) next.areaStyle = patchstyle(next.areaStyle, theme);
  if (Array.isArray(next.data)) next.data = next.data.map((item) => patchdatum(item, theme));
  return next;
}

function patchaxis(axis: unknown, theme: Theme): unknown {
  if (Array.isArray(axis)) return axis.map((item) => patchaxis(item, theme));
  if (!record(axis)) return axis;
  const line = record(axis.axisLine) ? axis.axisLine : {};
  const split = record(axis.splitLine) ? axis.splitLine : {};
  const label = record(axis.axisLabel) ? axis.axisLabel : {};
  const linestyle = record(line.lineStyle) ? line.lineStyle : {};
  const splitstyle = record(split.lineStyle) ? split.lineStyle : {};
  return {
    ...axis,
    axisLine: { ...line, lineStyle: { color: theme.edge, width: 1, ...linestyle } },
    splitLine: { ...split, lineStyle: { color: theme.grid, type: "dashed", ...splitstyle } },
    axisLabel: { color: theme.muted, fontFamily: theme.mono, fontSize: 11, ...label },
  };
}

function patchpointer(pointer: unknown, theme: Theme): Record<string, unknown> {
  const base = record(pointer) ? pointer : {};
  const shadow = record(base.shadowStyle) ? base.shadowStyle : {};
  const line = record(base.lineStyle) ? base.lineStyle : {};
  return {
    ...base,
    shadowStyle: { color: tint(theme.accent, 0.12), ...shadow },
    lineStyle: { color: theme.rim, width: 1, ...line },
  };
}

function patchtitle(title: unknown, theme: Theme): unknown {
  if (!record(title)) return title;
  const main = record(title.textStyle) ? title.textStyle : {};
  const sub = record(title.subtextStyle) ? title.subtextStyle : {};
  return {
    ...title,
    textStyle: { color: theme.ink, fontFamily: theme.mono, ...main },
    subtextStyle: { color: theme.muted, fontFamily: theme.font, ...sub },
  };
}

export function applytheme(option: Option, theme: Theme): Option {
  const raw = option as Record<string, unknown>;
  const tooltip = record(raw.tooltip) ? raw.tooltip : {};
  const legend = record(raw.legend) ? raw.legend : {};
  const text = record(raw.textStyle) ? raw.textStyle : {};
  const tiptext = record(tooltip.textStyle) ? tooltip.textStyle : {};
  const legtext = record(legend.textStyle) ? legend.textStyle : {};
  const series = Array.isArray(raw.series) ? raw.series.map((entry) => patchseries(entry, theme)) : raw.series;
  const next: Record<string, unknown> = {
    ...raw,
    backgroundColor: "transparent",
    color: Array.isArray(raw.color) ? raw.color.map((item) => resolvecolor(item, theme)) : theme.palette,
    textStyle: { color: theme.ink, fontFamily: theme.font, fontSize: 12, ...text },
    tooltip: {
      confine: true,
      backgroundColor: theme.surface,
      borderColor: theme.rim,
      borderWidth: 1,
      padding: [8, 10],
      extraCssText: `box-shadow: 0 8px 24px ${tint(theme.panel, 0.45)}; font-variant-numeric: tabular-nums;`,
      ...tooltip,
      axisPointer: patchpointer(tooltip.axisPointer, theme),
      textStyle: { color: theme.ink, fontFamily: theme.font, fontSize: 12, ...tiptext },
    },
    legend: {
      icon: "roundRect",
      itemWidth: 10,
      itemHeight: 10,
      itemGap: 14,
      ...legend,
      textStyle: { color: theme.muted, fontFamily: theme.font, fontSize: 11, ...legtext },
    },
  };
  if (series !== undefined) next.series = series;
  if ("xAxis" in raw) next.xAxis = patchaxis(raw.xAxis, theme);
  if ("yAxis" in raw) next.yAxis = patchaxis(raw.yAxis, theme);
  if ("title" in raw) next.title = patchtitle(raw.title, theme);
  return next as Option;
}
