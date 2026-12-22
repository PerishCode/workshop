import { readFile } from "node:fs/promises";
import path from "node:path";
import { z } from "zod";
import { exists, folders } from "../files.js";
import type { Issue } from "../issue.js";

const manifest = z.looseObject({
  skill: z.string().optional(),
  dependencies: z.record(z.string(), z.string()).optional(),
});

export type Binding = { tool: string; skill: string; file: string; dependencies: string[] };

export async function bindings(root: string, group = "tools"): Promise<Binding[]> {
  const out: Binding[] = [];
  for (const tool of await folders(path.join(root, group))) {
    const abs = path.join(root, group, tool, "package.json");
    if (!(await exists(abs))) continue;
    const result = manifest.safeParse(JSON.parse(await readFile(abs, "utf8")));
    if (!result.success || result.data.skill === undefined) continue;
    out.push({
      tool,
      skill: result.data.skill,
      file: path.relative(root, abs),
      dependencies: Object.keys(result.data.dependencies ?? {}),
    });
  }
  return out;
}

export async function bound(root: string): Promise<Map<string, Set<string>>> {
  const out = new Map<string, Set<string>>();
  for (const { tool, skill } of await bindings(root)) out.set(skill, (out.get(skill) ?? new Set()).add(tool));
  return out;
}

export async function binding(root: string): Promise<Issue[]> {
  const issues: Issue[] = [];
  for (const { file, skill, dependencies } of await bindings(root)) {
    if (!(await exists(path.join(root, "skills", skill, "SKILL.md")))) {
      issues.push({ file, rule: "skill-binding", message: `skill "${skill}" does not exist` });
    }
    if (dependencies.length > 0) {
      issues.push({
        file,
        rule: "skill-binding",
        message: `a tool bound to a skill ships without node_modules; remove dependencies: ${dependencies.join(", ")}`,
      });
    }
  }
  for (const { file } of await bindings(root, "packages")) {
    issues.push({ file, rule: "skill-binding", message: "only tools/ packages can bind to a skill" });
  }
  return issues;
}
