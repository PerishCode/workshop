import { spawnSync } from "node:child_process";
import { lstat, readdir, realpath, stat } from "node:fs/promises";
import path from "node:path";

export const ignored = new Set(["node_modules", "dist", "target", ".git", ".build", ".swiftpm"]);

export async function exists(target: string): Promise<boolean> {
  try {
    await stat(target);
    return true;
  } catch {
    return false;
  }
}

export async function directory(target: string): Promise<boolean> {
  try {
    return (await stat(target)).isDirectory();
  } catch {
    return false;
  }
}

export async function folders(dir: string): Promise<string[]> {
  if (!(await directory(dir))) return [];
  const entries = await readdir(dir, { withFileTypes: true });
  return entries
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
}

export async function walk(dir: string): Promise<string[]> {
  const out: string[] = [];
  async function visit(rel: string): Promise<void> {
    const entries = await readdir(path.join(dir, rel), { withFileTypes: true });
    for (const entry of entries) {
      if (ignored.has(entry.name)) continue;
      const child = rel ? path.join(rel, entry.name) : entry.name;
      if (entry.isDirectory()) await visit(child);
      else out.push(child);
    }
  }
  if (await directory(dir)) await visit("");
  return out.sort();
}

export async function list(root: string): Promise<string[]> {
  const top = spawnSync("git", ["-C", root, "rev-parse", "--show-toplevel"], { encoding: "utf8" });
  if (top.status !== 0 || (await realpath(top.stdout.trim())) !== (await realpath(root))) return walk(root);
  const result = spawnSync("git", ["-C", root, "ls-files", "-z", "--cached", "--others", "--exclude-standard"], {
    encoding: "utf8",
  });
  if (result.status !== 0) return walk(root);
  const out: string[] = [];
  for (const file of new Set(result.stdout.split("\0").filter(Boolean))) {
    try {
      await lstat(path.join(root, file));
      out.push(file);
    } catch {
      continue;
    }
  }
  return out.sort();
}
