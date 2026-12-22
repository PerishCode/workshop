import { spawnSync } from "node:child_process";
import { cp, mkdir, readdir, readFile, stat, writeFile } from "node:fs/promises";
import path from "node:path";
import { render } from "@workshop/template";

export type Tool = { name: string; skill: string };

export const parts = ["bin", "dist", "resources"];

export async function tools(root: string): Promise<Tool[]> {
  const base = path.join(root, "tools");
  const out: Tool[] = [];
  let names: string[];
  try {
    names = (await readdir(base, { withFileTypes: true }))
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name)
      .sort();
  } catch {
    return out;
  }
  for (const name of names) {
    let manifest: unknown;
    try {
      manifest = JSON.parse(await readFile(path.join(base, name, "package.json"), "utf8"));
    } catch {
      continue;
    }
    const skill = (manifest as { skill?: unknown }).skill;
    if (typeof skill === "string") out.push({ name, skill });
  }
  return out;
}

export async function merge(root: string, staging: string, build: boolean): Promise<string[]> {
  const bound = await tools(root);
  const merged: string[] = [];
  for (const { name, skill } of bound) {
    const dir = path.join(root, "tools", name);
    if (build) compile(dir);
    const target = path.join(staging, skill, "scripts", name);
    await mkdir(target, { recursive: true });
    for (const part of parts) {
      if (await present(path.join(dir, part)))
        await cp(path.join(dir, part), path.join(target, part), { recursive: true });
    }
    if (!(await present(path.join(target, "dist"))))
      throw new Error(`tools/${name} has no dist; build it before installing`);
    await writeFile(path.join(target, "package.json"), `${JSON.stringify({ type: "module" })}\n`);
    merged.push(`${skill}/${name}`);
  }
  for (const entry of await readdir(staging, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const known = new Set(bound.filter((tool) => tool.skill === entry.name).map((tool) => tool.name));
    await rewrite(path.join(staging, entry.name), known);
  }
  return merged;
}

async function rewrite(dir: string, known: Set<string>): Promise<void> {
  for (const file of await readdir(dir, { recursive: true })) {
    if (!file.endsWith(".md") || file.split(path.sep).includes("scripts")) continue;
    const abs = path.join(dir, file);
    const text = await readFile(abs, "utf8");
    const next = render(text, file.split(path.sep).join("/"), known);
    if (next !== text) await writeFile(abs, next);
  }
}

function compile(dir: string): void {
  const result = spawnSync(path.join(dir, "node_modules", ".bin", "tsc"), ["-p", "tsconfig.json"], {
    cwd: dir,
    stdio: "inherit",
  });
  if (result.status !== 0) throw new Error(`building ${path.basename(dir)} failed`);
}

async function present(target: string): Promise<boolean> {
  try {
    await stat(target);
    return true;
  } catch {
    return false;
  }
}
