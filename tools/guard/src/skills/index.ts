import { readFile } from "node:fs/promises";
import path from "node:path";
import { hardcoded, scripts } from "@workshop/template";
import { bound } from "./binding.js";
import type { Config } from "../config.js";
import { exists, folders, walk } from "../files.js";
import type { Issue } from "../issue.js";
import { frontmatter, lines, links } from "../markdown.js";

export async function skills(root: string, config: Config): Promise<Issue[]> {
  const base = path.join(root, "skills");
  const issues: Issue[] = [];
  const tools = await bound(root);
  for (const name of await folders(base)) {
    issues.push(
      ...(await skill(root, path.join(base, name), name, config.limits.markdown, tools.get(name) ?? new Set())),
    );
  }
  return issues;
}

async function skill(root: string, dir: string, name: string, limit: number, tools: Set<string>): Promise<Issue[]> {
  const issues: Issue[] = [];
  const rel = (target: string) => path.relative(root, target);
  const files = await walk(dir);
  const references = `references${path.sep}`;

  const edges = new Map<string, string[]>();
  for (const file of files.filter((candidate) => candidate.endsWith(".md"))) {
    const { found, targets } = await doc(root, dir, file, limit, tools);
    issues.push(...found);
    edges.set(file, targets);
  }

  if (files.includes("SKILL.md")) {
    const entry = path.join(dir, "SKILL.md");
    issues.push(...header(rel(entry), await readFile(entry, "utf8"), name));
    const reachable = reach("SKILL.md", edges);
    for (const file of files.filter((candidate) => candidate.startsWith(references))) {
      if (reachable.has(file)) continue;
      issues.push({
        file: rel(path.join(dir, file)),
        rule: "skill-orphan",
        message: "not reachable by links from SKILL.md",
      });
    }
  }
  return issues;
}

async function doc(
  root: string,
  dir: string,
  file: string,
  limit: number,
  tools: Set<string>,
): Promise<{ found: Issue[]; targets: string[] }> {
  const abs = path.join(dir, file);
  const rel = path.relative(root, abs);
  const text = await readFile(abs, "utf8");
  const found: Issue[] = [];
  const count = lines(text);
  if (count > limit) {
    found.push({ file: rel, rule: "markdown-length", message: `${count} lines exceeds the ${limit}-line limit` });
  }
  for (const tool of scripts(text)) {
    if (tools.has(tool)) continue;
    found.push({ file: rel, rule: "skill-script", message: `{{script:${tool}}} names no tool bound to this skill` });
  }
  if (text.split("\n").some((row) => hardcoded.test(row))) {
    found.push({
      file: rel,
      rule: "skill-script",
      message: "reference scripts through {{script:<tool>}}, not a literal path",
    });
  }
  const targets: string[] = [];
  for (const link of links(text)) {
    const target = path.resolve(path.dirname(abs), link);
    if (await exists(target)) targets.push(path.relative(dir, target));
    else found.push({ file: rel, rule: "markdown-link", message: `broken link: ${link}` });
  }
  return { found, targets };
}

function header(file: string, text: string, name: string): Issue[] {
  const fields = frontmatter(text);
  if (!fields) return [{ file, rule: "skill-frontmatter", message: "missing frontmatter block" }];
  const issues: Issue[] = [];
  if (fields.name !== name) {
    issues.push({ file, rule: "skill-frontmatter", message: `name must equal directory name "${name}"` });
  }
  if (!fields.description) {
    issues.push({ file, rule: "skill-frontmatter", message: "description is required" });
  }
  return issues;
}

function reach(start: string, edges: Map<string, string[]>): Set<string> {
  const seen = new Set<string>([start]);
  const queue = [start];
  while (queue.length > 0) {
    for (const next of edges.get(queue.shift()!) ?? []) {
      if (!seen.has(next)) {
        seen.add(next);
        queue.push(next);
      }
    }
  }
  return seen;
}
