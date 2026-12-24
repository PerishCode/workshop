import { spawnSync } from "node:child_process";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { allows, type Config } from "../config.js";
import type { Issue } from "../issue.js";
import { lines } from "../markdown.js";
import { indent } from "./indent.js";

const manifest = /^(apps\/(api|cli|lathe)|crates\/[^/]+)\/Cargo\.toml$/;
const source = /^((?:apps\/(?:api|cli|lathe)|crates\/[^/]+)\/(?:src|tests))\/(.+\.rs)$/;

export async function rust(root: string, files: string[], config: Config): Promise<Issue[]> {
  const issues = files.includes("Cargo.toml") ? layers(root, files, config) : [];
  const folders = new Map<string, Set<string>>();
  const { code, children, depth, indent: max } = config.limits;
  for (const file of files) {
    const match = source.exec(file);
    if (!match) continue;
    const parts = match[2].split("/");
    let dir = match[1];
    for (const part of parts) {
      const entries = folders.get(dir) ?? new Set<string>();
      folders.set(dir, entries.add(part));
      dir += "/" + part;
    }
    const text = await readFile(path.join(root, file), "utf8");
    if (parts.length > depth) issues.push({ file, rule: "rust-shape", message: "path exceeds depth " + depth });
    if (lines(text) > code) issues.push({ file, rule: "rust-shape", message: "file exceeds line limit " + code });
    const hit = indent(text, 4, max);
    if (hit) issues.push({ file, rule: "indent", message: `line ${hit.line} indent ${hit.depth} exceeds ${max}` });
    if (
      !match[2]
        .slice(0, -3)
        .split("/")
        .every((part) => config.names.value.test(part))
    ) {
      issues.push({ file, rule: "rust-shape", message: "expected single lowercase words and <word>.rs" });
    }
    if (comment(text)) issues.push({ file, rule: "rust-comments", message: "comments are not allowed" });
  }
  for (const [file, entries] of folders) {
    if (entries.size > children)
      issues.push({ file, rule: "rust-shape", message: "directory exceeds child limit " + children });
  }
  return issues;
}

function comment(text: string): boolean {
  const tokens = /(?:br|cr|r)(#*)"|"|'(?:\\.|[^'\\\n])'|\/[/*]/g;
  for (let token; (token = tokens.exec(text)); ) {
    if (token[0].startsWith("/")) return true;
    if (token[0].startsWith("'")) continue;
    if (token[1] !== undefined) {
      const end = '"' + token[1];
      const index = text.indexOf(end, tokens.lastIndex);
      if (index < 0) return false;
      tokens.lastIndex = index + end.length;
    } else {
      while (tokens.lastIndex < text.length) {
        const char = text[tokens.lastIndex++];
        if (char === '"') break;
        if (char === "\\") tokens.lastIndex++;
      }
    }
  }
  return false;
}

type Member = {
  "manifest_path": string;
  dependencies: { name: string; path?: string }[];
};

function layers(root: string, files: string[], config: Config): Issue[] {
  const result = spawnSync("cargo", ["metadata", "--offline", "--no-deps", "--format-version", "1"], {
    cwd: root,
    encoding: "utf8",
  });
  if (result.status !== 0) {
    return [{ file: "Cargo.toml", rule: "rust-layers", message: result.error?.message ?? result.stderr.trim() }];
  }
  const metadata = JSON.parse(result.stdout);
  const members: Member[] = metadata.packages;
  const issues: Issue[] = [];
  const pending = new Set(files.filter((file) => manifest.test(file)));
  for (const member of members) {
    const file = path.relative(metadata.workspace_root, member.manifest_path);
    if (!pending.delete(file)) continue;
    for (const dep of member.dependencies) {
      if (!dep.path && !/^workshop(?:-|d?$)/.test(dep.name)) continue;
      const target = dep.path ? path.relative(metadata.workspace_root, dep.path) : "";
      if (!allows(config.layers.rust, file, target)) {
        issues.push({ file, rule: "rust-layers", message: "forbidden dependency " + dep.name });
      }
    }
  }
  for (const file of pending) issues.push({ file, rule: "rust-layers", message: "missing workspace member" });
  return issues;
}
