import type { Bucket, Usagemetrics } from "@workshop/client";
import { displaylabel } from "../../../lib/format";

export interface Lanerow {
  key: string;
  label: string;
  turns: number;
  settled: number;
  firstpass: number;
  repairs: number;
  avgms: number;
  billable: number;
  wasted: number;
  taskshare: number;
  tokenshare: number;
}

export interface Offload {
  tasks: number;
  settled: number;
  billable: number;
  wasted: number;
  taskshare: number;
  tokenshare: number;
}

export interface Tierrow {
  key: string;
  label: string;
  turns: number;
  settled: number;
  firstpass: number;
  rate: number | null;
  repairs: number;
  avgms: number;
  billable: number;
  billablepertask: number | null;
  mspertask: number | null;
  wasted: number;
  warn: boolean;
  light: boolean;
}

export interface Providerrow {
  key: string;
  label: string;
  turns: number;
  settled: number;
  rate: number | null;
  avgms: number;
  billable: number;
  billablepertask: number | null;
  mspertask: number | null;
}

export interface Lightcompare {
  extlabel: string;
  sublabel: string;
  extbillable: number;
  subbillable: number;
  ratio: number;
}

export interface Mixsummary {
  lanes: Lanerow[];
  fallback: boolean;
  offload: Offload;
  tiers: Tierrow[];
  providers: Providerrow[];
  lightcompare: Lightcompare | null;
  totalsettled: number;
  totalbillable: number;
  maxtier: number;
  maxprovider: number;
  anywarn: boolean;
}

const laneorder: Record<string, number> = {
  subscription: 0,
  external_api: 1,
};

const tierorder: Record<string, number> = {
  "external_api:light": 0,
  "subscription:light": 1,
  "subscription:standard": 2,
  "subscription:heavy": 3,
  "external_api:standard": 4,
  "external_api:heavy": 5,
};

export function bucketbillable(bucket: Bucket): number {
  if (typeof bucket.billable_tokens === "number") return bucket.billable_tokens;
  return Math.max(0, bucket.usage.input - bucket.usage.cached) + bucket.usage.output;
}

export function avgturnms(bucket: Bucket): number {
  return bucket.turns > 0 ? Math.round(bucket.duration_ms / bucket.turns) : 0;
}

export function billablepertask(bucket: Bucket): number | null {
  const settled = bucket.settled_tasks ?? 0;
  return settled > 0 ? Math.round(bucketbillable(bucket) / settled) : null;
}

export function mspertask(bucket: Bucket): number | null {
  const settled = bucket.settled_tasks ?? 0;
  return settled > 0 ? Math.round(bucket.duration_ms / settled) : null;
}

export function firstpassrate(bucket: Bucket): number | null {
  const settled = bucket.settled_tasks ?? 0;
  if (settled <= 0) return null;
  const first = Math.max(0, Math.min(settled, bucket.first_pass_tasks ?? 0));
  return first / settled;
}

export function guardrailwarn(bucket: Bucket): boolean {
  if (!bucket.key.startsWith("external_api:")) return false;
  const settled = bucket.settled_tasks ?? 0;
  if (settled < 5) return false;
  const rate = firstpassrate(bucket);
  return rate !== null && rate < 0.75;
}

export function lanelabel(key: string, label?: string): string {
  if (key === "subscription") return "Subscription";
  if (key === "external_api") return "External API";
  return displaylabel(label?.trim() || key);
}

export function lanetierlabel(bucket: Bucket): string {
  const index = bucket.key.indexOf(":");
  if (index <= 0) return displaylabel(bucket.label || bucket.key);
  const lane = bucket.key.slice(0, index);
  const tier = bucket.key.slice(index + 1);
  const head = lanelabel(lane);
  const tail = tier ? tier[0].toUpperCase() + tier.slice(1) : "";
  return tail ? head + " · " + tail : head;
}

function emptybucket(key: string): Bucket {
  return {
    key,
    label: lanelabel(key),
    turns: 0,
    usage: { input: 0, output: 0, cached: 0, total: 0 },
    duration_ms: 0,
    billable_tokens: 0,
    settled_tasks: 0,
    first_pass_tasks: 0,
    repair_tasks: 0,
    wasted_tokens: 0,
  };
}

function mergebucket(target: Bucket, source: Bucket) {
  target.turns += source.turns;
  target.duration_ms += source.duration_ms;
  target.usage = {
    input: target.usage.input + source.usage.input,
    output: target.usage.output + source.usage.output,
    cached: target.usage.cached + source.usage.cached,
    total: target.usage.total + source.usage.total,
  };
  target.billable_tokens = (target.billable_tokens ?? 0) + bucketbillable(source);
  target.settled_tasks = (target.settled_tasks ?? 0) + (source.settled_tasks ?? 0);
  target.first_pass_tasks = (target.first_pass_tasks ?? 0) + (source.first_pass_tasks ?? 0);
  target.repair_tasks = (target.repair_tasks ?? 0) + (source.repair_tasks ?? 0);
  target.wasted_tokens = (target.wasted_tokens ?? 0) + (source.wasted_tokens ?? 0);
}

export function fallbacklanes(harnesses: Bucket[]): Bucket[] {
  const sub = emptybucket("subscription");
  const ext = emptybucket("external_api");
  for (const row of harnesses) {
    mergebucket(["pi", "lathe"].includes(row.key.trim().toLowerCase()) ? ext : sub, row);
  }
  return [sub, ext].filter((row) => row.turns > 0 || (row.settled_tasks ?? 0) > 0);
}

function buildcompare(tiers: Tierrow[]): Lightcompare | null {
  const ext = tiers.find((row) => row.key === "external_api:light" && row.settled > 0);
  if (!ext || ext.billablepertask === null) return null;
  const sub =
    tiers.find((row) => row.key === "subscription:light" && row.settled > 0) ??
    tiers.find((row) => row.key === "subscription:standard" && row.settled > 0);
  if (!sub || sub.billablepertask === null) return null;
  return {
    extlabel: "Light",
    sublabel: sub.key === "subscription:light" ? "Sub Light" : "Sub Standard",
    extbillable: ext.billablepertask,
    subbillable: sub.billablepertask,
    ratio: sub.billablepertask / Math.max(1, ext.billablepertask),
  };
}

export function buildmix(usage: Usagemetrics): Mixsummary {
  const fallback = !(usage.by_lane && usage.by_lane.length > 0);
  const rawlanes = fallback ? fallbacklanes(usage.by_harness) : [...(usage.by_lane ?? [])];
  rawlanes.sort((a, b) => (laneorder[a.key] ?? 9) - (laneorder[b.key] ?? 9));

  const totalsettled = rawlanes.reduce((sum, row) => sum + (row.settled_tasks ?? 0), 0);
  const totalbillable = rawlanes.reduce((sum, row) => sum + bucketbillable(row), 0);

  const lanes: Lanerow[] = rawlanes.map((row) => {
    const settled = row.settled_tasks ?? 0;
    const billable = bucketbillable(row);
    return {
      key: row.key,
      label: lanelabel(row.key, row.label),
      turns: row.turns,
      settled,
      firstpass: row.first_pass_tasks ?? 0,
      repairs: row.repair_tasks ?? 0,
      avgms: avgturnms(row),
      billable,
      wasted: row.wasted_tokens ?? 0,
      taskshare: totalsettled > 0 ? settled / totalsettled : 0,
      tokenshare: totalbillable > 0 ? billable / totalbillable : 0,
    };
  });

  const ext = lanes.find((row) => row.key === "external_api");
  const netbillable = Math.max(0, (ext?.billable ?? 0) - (ext?.wasted ?? 0));
  const offload: Offload = {
    tasks: ext?.firstpass ?? 0,
    settled: ext?.settled ?? 0,
    billable: netbillable,
    wasted: ext?.wasted ?? 0,
    taskshare: totalsettled > 0 ? (ext?.firstpass ?? 0) / totalsettled : 0,
    tokenshare: totalbillable > 0 ? netbillable / totalbillable : 0,
  };

  const tiers: Tierrow[] = (usage.by_lane_tier ?? [])
    .map((row) => ({
      key: row.key,
      label: lanetierlabel(row),
      turns: row.turns,
      settled: row.settled_tasks ?? 0,
      firstpass: row.first_pass_tasks ?? 0,
      rate: firstpassrate(row),
      repairs: row.repair_tasks ?? 0,
      avgms: avgturnms(row),
      billable: bucketbillable(row),
      billablepertask: billablepertask(row),
      mspertask: mspertask(row),
      wasted: row.wasted_tokens ?? 0,
      warn: guardrailwarn(row),
      light: row.key === "external_api:light",
    }))
    .sort((a, b) => (tierorder[a.key] ?? 9) - (tierorder[b.key] ?? 9) || b.billable - a.billable);

  const providers: Providerrow[] = (usage.by_provider ?? [])
    .map((row) => ({
      key: row.key,
      label: displaylabel(row.label || row.key),
      turns: row.turns,
      settled: row.settled_tasks ?? 0,
      rate: firstpassrate(row),
      avgms: avgturnms(row),
      billable: bucketbillable(row),
      billablepertask: billablepertask(row),
      mspertask: mspertask(row),
    }))
    .sort((a, b) => b.billable - a.billable || b.turns - a.turns);

  const lightcompare = buildcompare(tiers);

  return {
    lanes,
    fallback,
    offload,
    tiers,
    providers,
    lightcompare,
    totalsettled,
    totalbillable,
    maxtier: Math.max(1, ...tiers.map((row) => row.billable)),
    maxprovider: Math.max(1, ...providers.map((row) => row.billable)),
    anywarn: tiers.some((row) => row.warn),
  };
}
