const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

export function tokens(value: number) {
  return compact.format(value);
}

export function ctxlabel(usage?: { "context_used"?: number; "context_limit"?: number }) {
  const used = usage?.context_used ?? 0;
  if (used <= 0) return "";
  const limit = usage?.context_limit ?? 0;
  return limit > 0 ? `ctx ${tokens(used)} / ${tokens(limit)}` : `ctx ${tokens(used)}`;
}

export function duration(ms: number) {
  if (ms <= 0) return "0s";
  if (ms < 1000) return Math.round(ms) + "ms";
  if (ms < 60000) return (ms / 1000).toFixed(1) + "s";
  const minutes = Math.floor(ms / 60000);
  const seconds = Math.round((ms % 60000) / 1000);
  return minutes + "m " + seconds + "s";
}

function pad(value: number) {
  return String(value).padStart(2, "0");
}

export function clock(iso: string) {
  const date = new Date(iso);
  if (Number.isFinite(date.getTime())) {
    return `${pad(date.getHours())}:${pad(date.getMinutes())}`;
  }
  const match = iso.match(/T(\d{2}:\d{2})/);
  return match ? match[1] : iso;
}

export function datetime(iso: string) {
  const date = new Date(iso);
  if (Number.isFinite(date.getTime())) {
    return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
  }
  const match = iso.match(/^(\d{4}-\d{2}-\d{2})T(\d{2}:\d{2})/);
  return match ? match[1] + " " + match[2] : iso;
}

export function turnms(turn: { "started_at": string; "ended_at": string | null }) {
  const start = Date.parse(turn.started_at);
  const end = turn.ended_at ? Date.parse(turn.ended_at) : start;
  return Number.isFinite(start) && Number.isFinite(end) ? Math.max(0, end - start) : 0;
}

export function percent(ratio: number) {
  return Math.round(Math.max(0, Math.min(1, ratio)) * 100) + "%";
}

export function path(value: string) {
  const parts = value.split(/[\\/]/).filter(Boolean);
  return parts.length > 2 ? "…/" + parts.slice(-2).join("/") : value;
}

export function repo(value: string) {
  const parts = value.split(/[\\/]/).filter(Boolean);
  return parts.at(-1) ?? value;
}

export function digest(value: string) {
  return value.length > 10 ? value.slice(0, 8) : value;
}

export function active(state: string) {
  return ["queued", "accepted", "started", "streaming"].includes(state);
}

export function pulse(state: string) {
  return state === "streaming" || state === "started";
}

export function normusage(usage: { input: number; output: number; cached: number; total: number }, harness?: string) {
  const uncached =
    usage.cached > usage.input ||
    (harness === "antigravity" && usage.total >= usage.input + usage.cached + usage.output);
  const input = usage.cached > 0 && uncached ? usage.input + usage.cached : usage.input;
  return { ...usage, input };
}

export function cachehit(usage: { input: number; cached: number }) {
  return usage.input > 0 ? Math.min(1, usage.cached / usage.input) : 0;
}

export function sumusage(
  turns: { harness?: string; usage: { input: number; output: number; cached: number; total: number } }[],
) {
  let input = 0;
  let output = 0;
  let cached = 0;
  let total = 0;
  for (const turn of turns) {
    const item = normusage(turn.usage, turn.harness);
    input += item.input;
    output += item.output;
    cached += item.cached;
    total += item.total;
  }
  return { input, output, cached, total, hit: cachehit({ input, cached }) };
}

export function isleader(agent: { tags: string[] }) {
  return agent.tags.includes("system:leader");
}

export function isretired(agent: { "retired_at"?: string | null }) {
  return Boolean(agent.retired_at);
}

export function groupretired(group: { status: string; "retired_at"?: string | null }) {
  return Boolean(group.retired_at) || group.status === "archived";
}

export function hintstatus(
  group: { "hint_muted"?: boolean; "hint_until_human"?: boolean; "hint_snoozed_until"?: string | null },
  now = Date.now(),
) {
  if (group.hint_muted) return "Muted";
  if (group.hint_until_human) return "Snoozed until human";
  if (group.hint_snoozed_until) {
    const until = Date.parse(group.hint_snoozed_until);
    if (!Number.isNaN(until) && until > now) return "Snoozed " + clock(group.hint_snoozed_until);
  }
  return "";
}

const tiers: [Hintcadence, number][] = [
  ["15m", 15],
  ["30m", 30],
  ["1h", 60],
  ["2h", 120],
  ["6h", 360],
  ["24h", 1440],
];

export function snapcadence(mins: number): Hintcadence {
  if (!Number.isFinite(mins)) return "30m";
  let best: Hintcadence = "30m";
  let gap = Number.POSITIVE_INFINITY;
  for (const [cadence, value] of tiers) {
    const diff = Math.abs(mins - value);
    if (diff < gap) {
      gap = diff;
      best = cadence;
    }
  }
  return best;
}

export function cadencemins(cadence: Hintcadence): number | null {
  return tiers.find(([item]) => item === cadence)?.[1] ?? null;
}

export function effectivecadence(
  group: Pick<Group, "hint_muted" | "hint_until_human" | "hint_interval_mins">,
  globalmins = 30,
): Hintcadence {
  if (group.hint_muted) return "off";
  if (group.hint_until_human) return "until_human";
  return snapcadence(group.hint_interval_mins ?? globalmins);
}

export function snoozeremain(group: Pick<Group, "hint_snoozed_until">, now = Date.now()): string {
  if (!group.hint_snoozed_until) return "";
  const until = Date.parse(group.hint_snoozed_until);
  if (Number.isNaN(until) || until <= now) return "";
  const mins = Math.max(1, Math.ceil((until - now) / 60000));
  return mins >= 120 ? Math.round(mins / 60) + "h" : mins + "m";
}

export type Tone = "neutral" | "accent" | "ok" | "warn" | "danger";

export interface Liveness {
  signal?: Sign;
  solid: boolean;
  dot: boolean;
  pulse: boolean;
  tone: Tone;
  badge: string;
  badgetone: Tone;
  title: string;
  headerlabel: string;
  cadence: Hintcadence;
}

export function blocked(state?: string) {
  return state === "failed" || state === "limited" || state === "auth";
}

function cadenceinfo(group: Group, globalmins: number, now: number) {
  const cadence = effectivecadence(group, globalmins);
  const remain = snoozeremain(group, now);
  if (group.hint_muted) {
    return { cadence, kind: "off" as const, badge: "off", badgetone: "neutral" as Tone, label: "off" };
  }
  if (group.hint_until_human) {
    return { cadence, kind: "wait" as const, badge: "wait", badgetone: "warn" as Tone, label: "until human" };
  }
  if (remain) {
    return { cadence, kind: "wait" as const, badge: remain, badgetone: "warn" as Tone, label: "snoozed " + remain };
  }
  if (cadence === "15m" || cadence === "30m" || cadence === "1h") {
    return { cadence, kind: "tight" as const, badge: cadence, badgetone: "ok" as Tone, label: cadence + " heartbeat" };
  }
  return { cadence, kind: "slow" as const, badge: cadence, badgetone: "neutral" as Tone, label: cadence + " watch" };
}

export function liveness(group: Group, leader?: Agent, agents?: Agent[], globalmins = 30, now = Date.now()): Liveness {
  const cad = cadenceinfo(group, globalmins, now);
  const roster = agents ?? (leader ? [leader] : []);
  const fault = roster.find((item) => !item.retired_at && blocked(item.turn_state));
  if (fault) {
    return {
      signal: "alert",
      solid: true,
      dot: false,
      pulse: false,
      tone: "danger",
      badge: cad.badge,
      badgetone: cad.badgetone,
      title: `Alert (${fault.turn_state}) · Hints: ${cad.label}`,
      headerlabel: `${fault.turn_state} · ${cad.badge}`,
      cadence: cad.cadence,
    };
  }
  const live = !groupretired(group) && roster.some((item) => !item.retired_at && active(item.turn_state));
  if (live) {
    return {
      signal: undefined,
      solid: false,
      dot: true,
      pulse: true,
      tone: "ok",
      badge: cad.badge,
      badgetone: cad.badgetone,
      title: `Streaming · Hints: ${cad.label}`,
      headerlabel: `live · ${cad.badge}`,
      cadence: cad.cadence,
    };
  }
  if (cad.kind === "wait") {
    return {
      signal: "pause",
      solid: false,
      dot: false,
      pulse: false,
      tone: "warn",
      badge: cad.badge,
      badgetone: "warn",
      title: `Idle · Hints: ${cad.label}`,
      headerlabel: cad.badge === "wait" ? "wait" : "wait " + cad.badge,
      cadence: cad.cadence,
    };
  }
  if (cad.kind === "off") {
    return {
      signal: "off",
      solid: false,
      dot: false,
      pulse: false,
      tone: "neutral",
      badge: cad.badge,
      badgetone: "neutral",
      title: "Idle · Hints: off",
      headerlabel: "off",
      cadence: cad.cadence,
    };
  }
  return {
    signal: cad.kind === "tight" ? "heartbeat" : "clock",
    solid: false,
    dot: false,
    pulse: false,
    tone: cad.kind === "tight" ? "ok" : "neutral",
    badge: cad.badge,
    badgetone: cad.badgetone,
    title: `Idle · Hints: ${cad.label}`,
    headerlabel: cad.badge,
    cadence: cad.cadence,
  };
}

export function systags(tags: string[]) {
  return tags.filter((tag) => tag.startsWith("system:"));
}

export function usertags(tags: string[]) {
  return tags.filter((tag) => !tag.startsWith("system:"));
}

export function rolelabel(agent: { tags: string[] }) {
  return isleader(agent) ? "leader" : "worker";
}

export function parsetags(raw: string) {
  const unique = new Set(
    raw
      .split(/[,\s]+/)
      .map((item) => item.trim())
      .filter(Boolean),
  );
  return [...unique];
}

export function tone(value: string) {
  const key = value.toLowerCase();
  if (
    ["active", "streaming", "verified", "settled", "ready", "removed", "available", "done", "integrated"].includes(key)
  )
    return "ok";
  if (["failed", "rejected", "auth", "unverified", "missing", "p0"].includes(key)) return "danger";
  if (["limited", "paused", "pending", "partial", "retained", "in_review", "p1"].includes(key)) return "warn";
  if (["started", "queued", "accepted", "submitted", "repairing", "in_progress"].includes(key)) return "accent";
  return "neutral";
}
import type { Agent, Group, Harness, Harnessinfo, Hintcadence } from "@workshop/client";
import type { Sign } from "@workshop/components";
export { tagsign } from "@workshop/components";

export function harnessicon(harness: Harness) {
  return harness === "codex" ? "codex" : harness === "pi" ? "pi" : "agy";
}

export function harnesslabel(harness: string) {
  return harness.trim().toLowerCase() === "pi" ? "Lathe" : harness;
}

export function displaylabel(value: string) {
  return value.replace(/\bpi\b/gi, (match) => {
    if (match === "PI") return "LATHE";
    if (match === "Pi") return "Lathe";
    return "lathe";
  });
}

export function tagtone(tag: string): Tone {
  const key = tag.trim().toLowerCase();
  if (key === "system:leader") return "accent";
  if (key === "secretary:feedback-triage") return "warn";
  if (key.startsWith("secretary:")) return "accent";
  if (key === "patrol" || key === "hygiene" || key.endsWith(":patrol") || key.endsWith(":hygiene")) return "ok";
  return "neutral";
}

const agyfamilies = ["gemini-4-neon", "gemini-4-carbon", "gemini-helium", "gemini-pro-orchestrator"];

export function geminimodel(model: string) {
  const clean = model.trim();
  return agyfamilies.some(
    (family) => clean === family || (clean.startsWith(family + "-") && clean.length > family.length + 1),
  );
}

export function modelerror(harness: Harness, model: string) {
  const clean = model.trim();
  if (!clean || harness !== "antigravity") return "";
  return geminimodel(clean)
    ? ""
    : "Antigravity only supports gemini-4-neon, gemini-4-carbon, gemini-helium, or gemini-pro-orchestrator models.";
}

export function harnessmodels(harnesses: Harnessinfo[] | undefined, harness: Harness) {
  const raw = harnesses?.find((row) => row.kind === harness)?.models ?? [];
  return harness === "antigravity" ? raw.filter(geminimodel) : raw;
}

export function defaultmodel(harnesses: Harnessinfo[] | undefined, harness: Harness) {
  const info = harnesses?.find((row) => row.kind === harness);
  const models = harnessmodels(harnesses, harness);
  if (info?.default_model && (harness !== "antigravity" || geminimodel(info.default_model))) {
    return info.default_model;
  }
  return models[0] ?? "";
}
