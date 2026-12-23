import { tonetoken } from "./theme";
import type { Barinput, Barseries, Donutinput, Option, Splitinput, Streakinput, Tone, Unit } from "./types";

const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });
const defaulttones: Tone[] = ["accent", "ok", "warn", "danger", "neutral"];

export function formatvalue(value: number, unit: Unit = "count"): string {
  if (!Number.isFinite(value)) return "0";
  if (unit === "tokens") return compact.format(value);
  if (unit === "percent") return `${Math.round(value)}%`;
  if (unit === "duration") {
    if (value <= 0) return "0s";
    if (value < 1000) return `${Math.round(value)}ms`;
    if (value < 60000) return `${(value / 1000).toFixed(1)}s`;
    const mins = Math.floor(value / 60000);
    const secs = Math.round((value % 60000) / 1000);
    return `${mins}m ${secs}s`;
  }
  return compact.format(value);
}

function escapehtml(raw: string): string {
  return raw.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;");
}

function shortlabel(raw: string, limit = 18): string {
  return raw.length > limit ? `${raw.slice(0, limit - 1)}…` : raw;
}

type Tipitem = {
  "axisValueLabel"?: string;
  name?: string;
  "dataIndex"?: number;
  marker?: string;
  "seriesName"?: string;
  value?: unknown;
  "seriesIndex"?: number;
};

function bartip(series: Barseries[], unit: Unit) {
  return (params: unknown) => {
    const list = (Array.isArray(params) ? params : [params]) as Tipitem[];
    const first = list[0];
    const head = escapehtml(String(first?.axisValueLabel ?? first?.name ?? ""));
    const index = first?.dataIndex ?? -1;
    const lines = [head ? `<strong>${head}</strong>` : ""];
    for (const item of list) {
      const source = series[item.seriesIndex ?? -1];
      const value = index >= 0 ? (source?.tooltip?.[index] ?? item.value) : item.value;
      const val = typeof value === "number" ? value : Number(value ?? 0);
      const extra = index >= 0 ? source?.meta?.[index] : undefined;
      const suffix = extra ? ` (${escapehtml(extra)})` : "";
      const marker = item.marker ?? "";
      const name = escapehtml(String(item.seriesName ?? ""));
      lines.push(`${marker}${name}: <strong>${formatvalue(val, unit)}</strong>${suffix}`);
    }
    return lines.filter(Boolean).join("<br/>");
  };
}

function radiusfor(
  horizontal: boolean,
  stacked: boolean,
  index: number,
  total: number,
): [number, number, number, number] {
  if (stacked && index < total - 1) return [0, 0, 0, 0];
  return horizontal ? [0, 4, 4, 0] : [4, 4, 0, 0];
}

function bardata(row: Barseries, fallback: Tone) {
  if (!row.tones) return row.data;
  return row.data.map((value, cell) => ({
    value,
    itemStyle: { color: tonetoken(row.tones?.[cell] ?? fallback) },
  }));
}

export function baroption(input: Barinput): Option {
  const horizontal = input.horizontal ?? true;
  const stacked = input.stacked ?? false;
  const unit = input.unit ?? "count";
  const showlegend = input.legend ?? input.series.length > 1;
  const categories = input.categories;
  const valueaxis = {
    type: "value" as const,
    max: input.max,
    axisLine: { show: false },
    axisTick: { show: false },
    axisLabel: { formatter: (value: number) => formatvalue(value, unit) },
  };
  const categoryaxis = {
    type: "category" as const,
    data: categories,
    inverse: horizontal,
    axisTick: { show: false },
    splitLine: { show: false },
    axisLabel: { formatter: (value: string) => shortlabel(value, horizontal ? 20 : 12) },
  };
  const series = input.series.map((row, index) => {
    const fallback = row.tone ?? defaulttones[index % defaulttones.length];
    return {
      name: row.name,
      type: "bar" as const,
      stack: row.stack ?? (stacked ? "total" : undefined),
      barMaxWidth: 20,
      data: bardata(row, fallback),
      itemStyle: {
        color: tonetoken(fallback),
        opacity: row.opacity,
        borderRadius: radiusfor(horizontal, stacked, index, input.series.length),
      },
    };
  });
  return {
    grid: {
      left: horizontal ? 8 : 10,
      right: 14,
      top: showlegend ? 34 : 12,
      bottom: 8,
      containLabel: true,
    },
    tooltip: { trigger: "axis", axisPointer: { type: "shadow" }, formatter: bartip(input.series, unit) },
    legend: { show: showlegend, top: 2, left: 0 },
    xAxis: horizontal ? valueaxis : categoryaxis,
    yAxis: horizontal ? categoryaxis : valueaxis,
    series,
  };
}

export function donutoption(input: Donutinput): Option {
  const unit = input.unit ?? "tokens";
  const showlegend = input.legend ?? true;
  const data = input.items.map((item, index) => ({
    name: item.name,
    value: item.value,
    itemStyle: { color: tonetoken(item.tone ?? defaulttones[index % defaulttones.length]) },
  }));
  const title = input.total
    ? {
        text: input.total,
        subtext: input.caption ?? "",
        left: "center",
        top: showlegend ? "37%" : "42%",
        textStyle: { fontSize: 16, fontWeight: 700 },
        subtextStyle: { fontSize: 11 },
        itemGap: 2,
      }
    : undefined;
  return {
    title,
    tooltip: {
      trigger: "item",
      formatter: (param: unknown) => {
        const row = param as { marker?: string; name?: string; value?: number; percent?: number };
        const val = formatvalue(Number(row.value ?? 0), unit);
        const pct = Math.round(Number(row.percent ?? 0));
        return `${row.marker ?? ""}${escapehtml(String(row.name ?? ""))}: <strong>${val}</strong> (${pct}%)`;
      },
    },
    legend: { show: showlegend, bottom: 0, left: "center" },
    series: [
      {
        type: "pie",
        radius: ["56%", "78%"],
        center: ["50%", showlegend ? "44%" : "50%"],
        avoidLabelOverlap: true,
        padAngle: 2,
        itemStyle: { borderRadius: 4 },
        label: { show: false },
        labelLine: { show: false },
        data,
      },
    ],
  };
}

export function streakoption(input: Streakinput): Option {
  if (input.matrix) {
    return baroption({
      categories: input.matrix.categories,
      series: input.matrix.series,
      horizontal: false,
      stacked: true,
      unit: "count",
      legend: input.legend ?? true,
    });
  }
  const cats = input.categories ?? [];
  if (cats.length > 0) {
    const categories = cats.map((item) => item.category);
    const meta = cats.map((item) => `${formatvalue(item.duration, "duration")} · ${item.waves.toFixed(1)} waves`);
    const series: Barseries[] = [
      {
        name: "Base (1-2 ops)",
        tone: "ok",
        data: cats.map((item) => Math.max(0, item.ops - item.ge3ops)),
        meta,
      },
      {
        name: "Streak (3+ ops)",
        tone: "warn",
        data: cats.map((item) => item.ge3ops),
        meta,
      },
    ];
    return baroption({
      categories,
      horizontal: false,
      stacked: true,
      unit: "count",
      legend: input.legend ?? true,
      series,
    });
  }
  const buckets = input.buckets ?? [];
  const tones: Record<string, Tone> = { "1": "ok", "2-3": "accent", "4-6": "warn", "7+": "danger" };
  return baroption({
    categories: buckets.map((row) => row.bucket),
    horizontal: false,
    stacked: false,
    unit: "count",
    legend: false,
    series: [
      {
        name: "Operations",
        tone: "accent",
        data: buckets.map((row) => row.ops),
        meta: buckets.map((row) => `${row.streaks} streaks · ${formatvalue(row.duration, "duration")}`),
      },
      {
        name: "Streaks",
        tone: "neutral",
        tones: buckets.map((row) => tones[row.bucket] ?? "neutral"),
        data: buckets.map((row) => row.streaks),
      },
    ],
  });
}

export function splitoption(input: Splitinput): Option {
  const unit = input.unit ?? "percent";
  const stacked = input.stacked ?? true;
  const total = input.total ?? input.items.reduce((sum, item) => sum + item.value, 0);
  if (stacked) {
    const series = input.items.map((item, index) => {
      const value = unit === "percent" && total > 0 ? Math.round((item.value / total) * 1000) / 10 : item.value;
      return {
        name: item.label,
        data: [value],
        tone: item.tone ?? defaulttones[index % defaulttones.length],
        meta: item.detail ? [item.detail] : undefined,
      };
    });
    return baroption({
      categories: ["Share"],
      horizontal: true,
      stacked: true,
      unit,
      legend: input.legend ?? true,
      max: unit === "percent" ? 100 : undefined,
      series,
    });
  }
  return baroption({
    categories: input.items.map((item) => item.label),
    horizontal: true,
    stacked: false,
    unit,
    legend: false,
    max: unit === "percent" ? 100 : undefined,
    series: [
      {
        name: "Value",
        tone: "accent",
        data: input.items.map((item) => item.value),
        meta: input.items.map((item) => item.detail ?? ""),
      },
    ],
  });
}
