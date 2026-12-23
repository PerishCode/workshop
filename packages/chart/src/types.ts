import type { EChartsCoreOption, EChartsType } from "echarts/core";

export type Option = EChartsCoreOption;
export type Instance = EChartsType;
export type Renderer = "canvas" | "svg";
export type Tone = "neutral" | "accent" | "ok" | "warn" | "danger";
export type Unit = "tokens" | "duration" | "percent" | "count";

export type Theme = {
  ink: string;
  muted: string;
  edge: string;
  rim: string;
  grid: string;
  surface: string;
  panel: string;
  accent: string;
  ok: string;
  warn: string;
  danger: string;
  font: string;
  mono: string;
  palette: string[];
};

export type Barseries = {
  name: string;
  data: number[];
  tone?: Tone;
  tones?: Tone[];
  stack?: string;
  meta?: string[];
  opacity?: number;
  tooltip?: number[];
};

export type Barinput = {
  categories: string[];
  series: Barseries[];
  horizontal?: boolean;
  stacked?: boolean;
  unit?: Unit;
  legend?: boolean;
  max?: number;
};

export type Donutitem = {
  name: string;
  value: number;
  tone?: Tone;
};

export type Donutinput = {
  items: Donutitem[];
  total?: string;
  caption?: string;
  unit?: Unit;
  legend?: boolean;
};

export type Streakcategory = {
  category: string;
  ops: number;
  ge3ops: number;
  duration: number;
  waves: number;
};

export type Streakbucket = {
  bucket: string;
  streaks: number;
  ops: number;
  duration: number;
  ratio: number;
};

export type Streakmatrix = {
  categories: string[];
  series: Barseries[];
};

export type Streakinput = {
  categories?: Streakcategory[];
  buckets?: Streakbucket[];
  matrix?: Streakmatrix;
  legend?: boolean;
};

export type Splititem = {
  label: string;
  value: number;
  tone?: Tone;
  detail?: string;
};

export type Splitinput = {
  items: Splititem[];
  unit?: Unit;
  total?: number;
  stacked?: boolean;
  legend?: boolean;
};
