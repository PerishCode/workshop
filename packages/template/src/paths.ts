import { homedir } from "node:os";
import path from "node:path";

export function state(env: NodeJS.ProcessEnv = process.env): string {
  const base = env.XDG_STATE_HOME || path.join(homedir(), ".local", "state");
  return path.join(base, "workshop", "skills");
}

export function agents(home = homedir()): string[] {
  return [path.join(home, ".codex", "skills"), path.join(home, ".gemini", "antigravity-cli", "skills")];
}

export function inside(child: string, parent: string): boolean {
  const rel = path.relative(parent, child);
  return rel !== "" && !rel.startsWith("..") && !path.isAbsolute(rel);
}
