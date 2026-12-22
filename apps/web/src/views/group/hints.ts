import type { Agent, Group, Grouphint, Hintconfig, Payload, Rebind, Template, Turn } from "@workshop/client";

export function demohint(): Hintconfig {
  return {
    enabled: true,
    interval_mins: 30,
    condition: "open_work",
    max_consecutive: 3,
    message:
      "Idle check: review open tasks/items and board updates. Advance work if needed, or run `workshop group hint mute` to silence idle hints for this group.",
  };
}

export function demoturn(
  id: string,
  agent: Agent,
  lease: string,
  text: string,
  steer: boolean,
  state: Agent["turn_state"],
): Turn {
  return {
    id,
    group_id: agent.group_id,
    agent_id: agent.id,
    lease_id: lease,
    template_id: agent.template_id,
    harness: agent.harness,
    model: agent.model,
    state,
    origin: "human",
    source_label: "Operator",
    source_ref: null,
    prompt: text,
    output: "Demo response · " + (steer ? "Course updated." : "Prompt received."),
    tools: [],
    usage: { input: 240, output: 64, cached: 0, total: 304 },
    started_at: new Date().toISOString(),
    ended_at: null,
    error: null,
  };
}

export function demoretire(item: Group, reason?: string): Group {
  const clean = reason?.trim() || null;
  const now = new Date().toISOString();
  return {
    ...item,
    status: "archived",
    retired_at: now,
    retire_reason: clean,
    updated_at: now,
  };
}

import { cadencemins, snapcadence } from "../../lib/format";

export const cadenceoptions: { value: string; label: string }[] = [
  { value: "15m", label: "15m" },
  { value: "30m", label: "30m" },
  { value: "1h", label: "1h" },
  { value: "2h", label: "2h" },
  { value: "6h", label: "6h" },
  { value: "24h", label: "24h" },
];

export function demogrouphint(item: Group, body: Grouphint): Group {
  const snapped =
    typeof body.interval_mins === "number" ? cadencemins(snapcadence(body.interval_mins)) : body.interval_mins;
  const interval = snapped !== undefined ? snapped : item.hint_interval_mins;
  const base = {
    ...item,
    hint_muted: false,
    hint_until_human: false,
    hint_snoozed_until: null,
    hint_interval_mins: interval,
  };
  if (body.cadence === "off") return { ...base, hint_muted: true };
  if (body.cadence === "until_human") return { ...base, hint_until_human: true };
  if (body.cadence) {
    return { ...base, hint_consecutive: 0, hint_interval_mins: cadencemins(body.cadence) };
  }
  if (body.action === "mute") return { ...base, hint_muted: true };
  if (body.action === "unmute") return { ...base, hint_consecutive: 0 };
  if (body.until_human) return { ...base, hint_until_human: true };
  const mins = body.snooze_mins ?? 120;
  return { ...base, hint_snoozed_until: new Date(Date.now() + mins * 60000).toISOString() };
}

export function hintlabel(input?: Grouphint | Grouphint["action"]): string {
  const body = typeof input === "string" || !input ? { action: input } : input;
  if (body.cadence === "off" || body.action === "mute") return "Idle hints muted";
  if (body.action === "unmute") return "Idle hints unmuted";
  if (body.cadence === "until_human" || body.action === "snooze") return "Idle hints snoozed";
  if (body.cadence) return `Idle cadence set to ${body.cadence}`;
  return "Idle hints updated";
}

export function demorebind(agent: Agent, templates: Template[], body: Rebind, lease: string): Agent {
  const preset = body.template_id
    ? templates.find((row) => row.id === body.template_id)
    : body.template
      ? templates.find((row) => row.name === body.template || row.id === body.template)
      : undefined;
  return {
    ...agent,
    template_id: preset ? preset.id : agent.template_id,
    harness: body.harness ?? preset?.harness ?? agent.harness,
    tier: body.tier ?? preset?.tier ?? agent.tier,
    model: body.model ?? preset?.model ?? agent.model,
    effort: body.effort ?? preset?.effort ?? agent.effort,
    context: body.context ?? (preset?.context || agent.context),
    cwd: body.cwd ?? agent.cwd,
    provider_id: body.provider_id ?? preset?.provider_id ?? agent.provider_id,
    active_lease: lease,
    turn_state: "completed",
  };
}

export function retireevents(agents: Agent[], group: Group): Payload[] {
  if (!group.retired_at) return [];
  const stamp = group.retired_at;
  return agents
    .filter((agent) => agent.group_id === group.id && !agent.retired_at)
    .map((agent) => ({
      type: "agent_changed",
      data: { ...agent, active_lease: null, turn_state: "cancelled", retired_at: stamp },
    }));
}
