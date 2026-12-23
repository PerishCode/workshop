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
