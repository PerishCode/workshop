import type { Snapshot } from "@workshop/client";
import type { Sign } from "@workshop/components";
import { isleader, tagsign, usertags } from "../lib/format";

export function targets(data: Snapshot) {
  const secid = data.secretary?.group_id;
  if (!secid) return [];
  const rank = (a: { name: string; tags: string[] }) => {
    const t = a.tags.map((item) => item.toLowerCase());
    const n = a.name.toLowerCase();
    if (t.includes("domain:platform") || n === "forge" || n === "platform-sec") return 0;
    if (t.includes("secretary:feedback-triage") || n === "feedback-triage") return 1;
    return isleader(a) ? 2 : 3;
  };
  const seats = data.agents
    .filter((row) => row.group_id === secid && !row.retired_at)
    .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  return seats.map((agent, idx) => {
    const tags = usertags(agent.tags);
    const domain = tags.find((tag) => tag.toLowerCase().startsWith("domain:"));
    const known = (domain && tagsign(domain) ? domain : null) ?? tags.find((tag) => tagsign(tag));
    const icon: Sign = (known ? tagsign(known) : null) ?? (isleader(agent) ? "leader" : "secretary");
    return {
      id: agent.id,
      label: "@" + agent.name,
      icon,
      badge: domain ? domain.slice(7) : isleader(agent) ? "leader" : undefined,
      default: idx === 0,
    };
  });
}

export function basename(raw?: string | null): string {
  if (!raw) return "";
  const parts = raw
    .split(/[\\/]/)
    .map((item) => item.trim())
    .filter(Boolean);
  return parts.at(-1) ?? "";
}

export function scope(
  target?: { "repo_root"?: string | null; "worktree_path"?: string | null; cwd?: string | null } | null,
  secretary = false,
): string {
  if (secretary || !target) return "Global Secretary";
  for (const candidate of [target.repo_root, target.worktree_path, target.cwd]) {
    const name = basename(candidate);
    if (name) return name;
  }
  return "Global Secretary";
}

export function placeholder(group?: string | null, agent?: string | null, running = false): string {
  const first = group?.trim() ?? "";
  const second = agent?.trim() ?? "";
  const target = first && second ? `${first} · ${second}` : first || second;
  if (running) return target ? `Steer ${target}…` : "Steer or clarify the live turn…";
  return target ? `Message ${target}` : "Message…";
}
