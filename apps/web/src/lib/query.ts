import type { Agent, Group, Snapshot } from "@workshop/client";
import { active, groupretired, isleader } from "./format";

interface Token {
  raw: string;
  quoted: boolean;
}

interface Term {
  negate: boolean;
  field: string;
  value: string;
}

const fields = new Set([
  "status",
  "s",
  "is",
  "tag",
  "harness",
  "h",
  "model",
  "m",
  "tier",
  "agent",
  "a",
  "leader",
  "repo",
  "cwd",
  "title",
  "goal",
]);

function tokenize(input: string): Token[] {
  const out: Token[] = [];
  let index = 0;
  while (index < input.length) {
    while (index < input.length && /\s/.test(input[index])) index++;
    if (index >= input.length) break;
    let raw = "";
    let quoted = false;
    let open = false;
    while (index < input.length && (open || !/\s/.test(input[index]))) {
      const char = input[index++];
      if (char === '"') {
        open = !open;
        quoted = true;
      } else raw += char;
    }
    if (raw) out.push({ raw, quoted });
  }
  return out;
}

function parse(token: Token): Term | undefined {
  let raw = token.raw;
  let negate = false;
  if (raw.startsWith("-") && raw.length > 1) {
    negate = true;
    raw = raw.slice(1);
  }
  const split = raw.indexOf(":");
  if (split > 0) {
    const key = raw.slice(0, split).toLowerCase();
    const rest = raw.slice(split + 1).toLowerCase();
    if (fields.has(key) && rest) return { negate, field: key, value: rest };
  }
  const value = raw.toLowerCase();
  return value ? { negate, field: "", value } : undefined;
}

function clauses(input: string): Term[][] {
  const groups: Term[][] = [];
  let current: Term[] = [];
  for (const token of tokenize(input)) {
    if (!token.quoted && token.raw === "OR") {
      if (current.length) groups.push(current);
      current = [];
      continue;
    }
    const term = parse(token);
    if (term) current.push(term);
  }
  if (current.length) groups.push(current);
  return groups;
}

function wantsarchived(list: Term[][]): boolean {
  return list.some((branch) =>
    branch.some((term) => {
      if (term.negate) return false;
      if (
        (term.field === "status" || term.field === "s") &&
        (term.value === "archived" || term.value === "retired" || term.value === "all")
      ) {
        return true;
      }
      return term.field === "is" && (term.value === "archived" || term.value === "retired");
    }),
  );
}

function matchis(group: Group, agents: Agent[], value: string): boolean {
  if (value === "retired") return groupretired(group);
  if (["active", "paused", "completed", "archived"].includes(value)) return group.status === value;
  if (value === "running" || value === "live") return agents.some((a) => !!a.active_lease && active(a.turn_state));
  if (value === "idle") return agents.length > 0 && !agents.some((a) => !!a.active_lease && active(a.turn_state));
  if (value === "error") return agents.some((a) => ["failed", "limited", "auth"].includes(a.turn_state));
  if (value === "empty") return agents.length === 0;
  return false;
}

function matchfield(group: Group, agents: Agent[], field: string, value: string): boolean {
  if (field === "status" || field === "s") {
    if (value === "all") return true;
    if (value === "retired") return groupretired(group);
    if (value === "other") return !groupretired(group) && group.status !== "active";
    return group.status === value;
  }
  if (field === "is") return matchis(group, agents, value);
  if (field === "tag") return agents.some((a) => a.tags.some((tag) => tag.toLowerCase().includes(value)));
  if (field === "harness" || field === "h") {
    const target = value === "agy" ? "antigravity" : value;
    return agents.some((a) => a.harness.toLowerCase().includes(target));
  }
  if (field === "model" || field === "m") return agents.some((a) => a.model.toLowerCase().includes(value));
  if (field === "tier") return agents.some((a) => a.tier.toLowerCase() === value);
  if (field === "agent" || field === "a") return agents.some((a) => a.name.toLowerCase().includes(value));
  if (field === "leader") {
    const head = agents.find((a) => a.id === group.leader_agent_id) ?? agents.find(isleader);
    return head ? head.name.toLowerCase().includes(value) : false;
  }
  if (field === "repo" || field === "cwd") {
    return agents.some((a) => [a.repo_root ?? "", a.cwd ?? "", a.branch ?? ""].join(" ").toLowerCase().includes(value));
  }
  if (field === "title") return group.title.toLowerCase().includes(value);
  if (field === "goal") return (group.goal ?? "").toLowerCase().includes(value);
  return false;
}

function haystack(group: Group, agents: Agent[]): string {
  const extra = agents
    .map((a) =>
      [a.name, ...a.tags, a.harness, a.model, a.tier, a.repo_root ?? "", a.cwd ?? "", a.branch ?? ""].join(" "),
    )
    .join(" ");
  return [group.title, group.goal ?? "", group.status, extra].join(" ").toLowerCase();
}

function matchterm(group: Group, agents: Agent[], text: string, term: Term): boolean {
  const ok = term.field ? matchfield(group, agents, term.field, term.value) : text.includes(term.value);
  return term.negate ? !ok : ok;
}

export function querygroups(data: Snapshot, query: string): Group[] {
  const parsed = clauses(query);
  const archived = wantsarchived(parsed);
  const matches = data.groups.filter((group) => {
    if (!archived && groupretired(group)) return false;
    if (!parsed.length) return true;
    const agents = data.agents.filter((a) => a.group_id === group.id && !a.retired_at);
    const text = haystack(group, agents);
    return parsed.some((branch) => branch.every((term) => matchterm(group, agents, text, term)));
  });
  if (!parsed.length) return matches;
  const ids = new Set(matches.map((row) => row.id));
  for (const row of matches) {
    let parent = data.groups.find((candidate) => candidate.id === row.parent_group_id);
    while (parent) {
      ids.add(parent.id);
      parent = data.groups.find((candidate) => candidate.id === parent?.parent_group_id);
    }
  }
  return data.groups.filter((row) => ids.has(row.id));
}
