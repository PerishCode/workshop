import { readFile, readdir } from "node:fs/promises";
import path from "node:path";
import type { Config } from "../config.js";
import type { Issue } from "../issue.js";
import { lines } from "../markdown.js";
import { indent } from "./indent.js";
const source = /^clients\/([^/]+)\/(Sources|Tests)\/([^/]+)\/(.+\.swift)$/;
const call = /Color\s*\(\s*(red\s*:|\.sRGB\s*,|hex\s*:)|NSColor\s*\(\s*(red\s*:|srgbRed\s*:|calibratedRed\s*:)/;
const hex = /#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?\b/;
export async function swift(root: string, files: string[], config: Config): Promise<Issue[]> {
  const issues: Issue[] = [];
  const folders = new Map<string, Set<string>>();
  for (const file of files) {
    if (!source.test(file)) continue;
    const text = await readFile(path.join(root, file), "utf8");
    const view = /:\s*View\b|some\s+View\b/.test(text);
    const limit = view ? config.swift.view : config.swift.code;
    if (!config.swift.file.test(path.basename(file)))
      issues.push({ file, rule: "swift-shape", message: "expected UpperCamelCase.swift" });
    if (lines(text) > limit) issues.push({ file, rule: "swift-shape", message: `file exceeds line limit ${limit}` });
    const hit = indent(text, 4, config.swift.indent);
    if (hit)
      issues.push({
        file,
        rule: "swift-shape",
        message: `line ${hit.line} indent ${hit.depth} exceeds ${config.swift.indent}`,
      });
    if (file.split("/").slice(3).length > config.swift.depth)
      issues.push({ file, rule: "swift-shape", message: `path exceeds depth ${config.swift.depth}` });
    if (comment(text)) issues.push({ file, rule: "swift-comments", message: "comments are not allowed" });
    if (
      file.startsWith("clients/") &&
      file.split("/")[2] === "Sources" &&
      path.basename(file) !== "Theme.swift" &&
      (call.test(strip(text)) || hex.test(text))
    )
      issues.push({ file, rule: "swift-color", message: "use semantic colors or Theme.swift" });
  }
  await breadth(root, folders);
  for (const [file, entries] of folders)
    if (entries.size > config.swift.children)
      issues.push({ file, rule: "swift-shape", message: `directory exceeds ${config.swift.children} children` });
  return issues;
}
async function breadth(root: string, folders: Map<string, Set<string>>): Promise<void> {
  for (const client of await readdir(path.join(root, "clients"), { withFileTypes: true }).catch(() => []))
    if (client.isDirectory())
      for (const base of ["Sources", "Tests"])
        await visit(path.join(root, "clients", client.name, base), `clients/${client.name}/${base}`, folders);
}
async function visit(abs: string, rel: string, folders: Map<string, Set<string>>): Promise<void> {
  let entries;
  try {
    entries = await readdir(abs, { withFileTypes: true });
  } catch {
    return;
  }
  folders.set(
    rel,
    new Set(entries.filter((entry) => entry.name !== ".build" && entry.name !== ".swiftpm").map((entry) => entry.name)),
  );
  for (const entry of entries)
    if (entry.isDirectory() && entry.name !== ".build" && entry.name !== ".swiftpm")
      await visit(path.join(abs, entry.name), `${rel}/${entry.name}`, folders);
}
function strip(text: string): string {
  return text.replace(/"(?:\\.|[^"\\])*"/g, "");
}
function comment(text: string): boolean {
  let string = false;
  let block = false;
  for (let index = 0; index < text.length; index++) {
    const char = text[index];
    const next = text[index + 1];
    if (char === "\\" && string) {
      index++;
      continue;
    }
    if (char === '"') string = !string;
    if (string) continue;
    if (!block && char === "/" && next === "/") return true;
    if (!block && char === "/" && next === "*") {
      block = true;
      index++;
      continue;
    }
    if (block && char === "*" && next === "/") return true;
  }
  return block;
}
