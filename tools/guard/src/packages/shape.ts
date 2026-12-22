import { readdir, readFile } from "node:fs/promises";
import path from "node:path";
import { directory, ignored, walk } from "../files.js";
import type { Issue } from "../issue.js";
import { lines } from "../markdown.js";
import { indent } from "./indent.js";
import { type Package, scanned } from "./index.js";

export async function shape(pkg: Package): Promise<Issue[]> {
  const issues: Issue[] = [];
  for (const folder of scanned) {
    for (const file of await walk(path.join(pkg.dir, folder))) {
      issues.push(...(await inspect(pkg, folder, file)));
    }
  }
  await breadth(pkg, pkg.dir, issues);
  return issues;
}

async function inspect(pkg: Package, folder: string, file: string): Promise<Issue[]> {
  const { code, depth, indent: max } = pkg.config.limits;
  const abs = path.join(pkg.dir, folder, file);
  const rel = pkg.rel(abs);
  const text = await readFile(abs, "utf8");
  const issues: Issue[] = [];
  const count = lines(text);
  if (count > code) {
    issues.push({ file: rel, rule: "file-length", message: `${count} lines exceeds the ${code}-line limit` });
  }
  const hit = indent(text, 2, max);
  if (hit) {
    issues.push({ file: rel, rule: "indent", message: `line ${hit.line} indent ${hit.depth} exceeds ${max}` });
  }
  const segments = file.split(path.sep);
  if (folder !== "bin" && segments.length > depth) {
    issues.push({
      file: rel,
      rule: "path-depth",
      message: `${segments.length} levels under ${folder}/ exceeds ${depth}`,
    });
  }
  if (folder !== "bin" && !named(segments, pkg.config.names, folder)) {
    const expected =
      folder === "tests" ? "<word>.test.ts or <word>.json" : "<word>.ts, <word>.scss, <word>.css or <Word>.svelte";
    issues.push({ file: rel, rule: "file-name", message: `directories must be single words and files ${expected}` });
  }
  return issues;
}

function named(segments: string[], names: Package["config"]["names"], folder: string): boolean {
  const file = segments[segments.length - 1];
  if (!segments.slice(0, -1).every((segment) => names.value.test(segment))) return false;
  if (folder === "src" && file.endsWith(".svelte")) return names.type.test(file.slice(0, -7));
  const stem = file.replace(folder === "tests" ? /\.(test\.ts|json)$/ : /\.(ts|scss|css)$/, "");
  return file !== stem && names.value.test(stem);
}

async function breadth(pkg: Package, dir: string, issues: Issue[]): Promise<void> {
  const limit = pkg.config.limits.children;
  const entries = (await readdir(dir, { withFileTypes: true })).filter((entry) => !ignored.has(entry.name));
  if (entries.length > limit) {
    issues.push({
      file: pkg.rel(dir) || ".",
      rule: "directory-size",
      message: `${entries.length} entries exceeds ${limit}`,
    });
  }
  for (const entry of entries) {
    const child = path.join(dir, entry.name);
    if (await directory(child)) await breadth(pkg, child, issues);
  }
}
