import { readFile, readdir } from "node:fs/promises";
import path from "node:path";
import type { Config } from "../config.js";
import { exists } from "../files.js";
import type { Issue } from "../issue.js";
import { lines } from "../markdown.js";
import { indent } from "./indent.js";
const source = /^clients\/([^/]+)\/(Sources|Tests)\/([^/]+)\/(.+\.swift)$/;
const call = /Color\s*\(\s*(red\s*:|\.sRGB\s*,|hex\s*:)|NSColor\s*\(\s*(red\s*:|srgbRed\s*:|calibratedRed\s*:)/;
const hex = /#[0-9a-fA-F]{6}(?:[0-9a-fA-F]{2})?\b/;
const importing =
  /(?:^|[\s;])(?:@[A-Za-z0-9_]+\s+)*(?:(?:public|internal|private|package)\s+)?import\s+(?:(?:typealias|struct|class|enum|protocol|let|var|func)\s+)?([A-Za-z_][A-Za-z0-9_]*)/g;
const skip = new Set([".build", ".swiftpm"]);
export async function swift(root: string, files: string[], config: Config, strict = false): Promise<Issue[]> {
  const issues: Issue[] = [];
  const folders = new Map<string, Set<string>>();
  const modern = await active(root, strict);
  const macos = config.swift.macos;
  if (modern) issues.push(...(await topology(root, macos)));
  for (const file of files) {
    const match = source.exec(file);
    if (!match) continue;
    const [, client, kind, target] = match;
    const ismacos = modern && client === "macos";
    const text = await readFile(path.join(root, file), "utf8");
    const clean = strip(text);
    const limit = ceiling(config, text, kind, target, ismacos);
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
    if (kind === "Sources" && path.basename(file) !== "Theme.swift" && (call.test(clean) || hex.test(text)))
      issues.push({ file, rule: "swift-color", message: "use semantic colors or Theme.swift" });
    if (ismacos && kind === "Sources") issues.push(...hygiene(file, target, clean, macos));
  }
  await breadth(root, folders);
  for (const [file, entries] of folders) {
    const max = modern && file.startsWith("clients/macos/") ? macos.children : config.swift.children;
    if (entries.size > max) issues.push({ file, rule: "swift-shape", message: `directory exceeds ${max} children` });
  }
  return issues;
}
async function active(root: string, strict: boolean): Promise<boolean> {
  if (strict) return true;
  const flag = process.env.GUARD_MACOS_V2;
  if (flag === "1" || flag === "true") return true;
  const base = path.join(root, "clients/macos/Sources");
  return (await exists(path.join(base, "WorkshopKit"))) || (await exists(path.join(base, "WorkshopUI")));
}
function ceiling(config: Config, text: string, kind: string, target: string, ismacos: boolean): number {
  if (ismacos) {
    const key = kind === "Tests" ? "Tests" : target;
    return config.swift.macos.lines[key] ?? config.swift.code;
  }
  const view = /:\s*View\b|some\s+View\b/.test(text);
  return view ? config.swift.view : config.swift.code;
}
async function topology(root: string, macos: Config["swift"]["macos"]): Promise<Issue[]> {
  const issues: Issue[] = [];
  const base = path.join(root, "clients/macos");
  const entries = await readdir(base, { withFileTypes: true }).catch(() => []);
  for (const entry of entries) {
    if (skip.has(entry.name)) continue;
    if (!macos.root.includes(entry.name))
      issues.push({
        file: `clients/macos/${entry.name}`,
        rule: "swift-shape",
        message: `unexpected macOS root entry "${entry.name}"`,
      });
  }
  const sources = await readdir(path.join(base, "Sources"), { withFileTypes: true }).catch(() => []);
  for (const entry of sources) {
    if (skip.has(entry.name)) continue;
    if (!entry.isDirectory() || !macos.targets.includes(entry.name))
      issues.push({
        file: `clients/macos/Sources/${entry.name}`,
        rule: "swift-shape",
        message: `forbidden macOS target "${entry.name}"`,
      });
  }
  return issues;
}
function hygiene(file: string, target: string, clean: string, macos: Config["swift"]["macos"]): Issue[] {
  const issues: Issue[] = [];
  const mods = modules(clean);
  const blocked = macos.dag[target] ?? [];
  for (const mod of mods)
    if (blocked.includes(mod)) issues.push({ file, rule: "swift-layers", message: `${target} must not import ${mod}` });
  for (const token of macos.legacy)
    if (boundary(token).test(clean))
      issues.push({ file, rule: "swift-hygiene", message: `legacy API ${token} is not allowed` });
  const inner = file.slice("clients/macos/Sources/".length);
  if (macos.bridge.allow.some((prefix) => inner.startsWith(prefix))) return issues;
  for (const token of macos.bridge.tokens) {
    const hit = token === "AppKit" ? mods.includes(token) : boundary(token).test(clean);
    if (!hit) continue;
    issues.push({
      file,
      rule: "swift-layers",
      message: `${token} is allowed only in ${macos.bridge.allow.join(", ")}`,
    });
  }
  return issues;
}
function modules(clean: string): string[] {
  const found = new Set<string>();
  for (const match of clean.matchAll(importing)) found.add(match[1]);
  return [...found];
}
function boundary(token: string): RegExp {
  const escaped = token.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const prefix = token.startsWith("@") ? "(?<![A-Za-z0-9_])" : "(?<![A-Za-z0-9_@])";
  return new RegExp(`${prefix}${escaped}(?![A-Za-z0-9_])`);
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
  folders.set(rel, new Set(entries.filter((entry) => !skip.has(entry.name)).map((entry) => entry.name)));
  for (const entry of entries)
    if (entry.isDirectory() && !skip.has(entry.name))
      await visit(path.join(abs, entry.name), `${rel}/${entry.name}`, folders);
}
function strip(text: string): string {
  return text.replace(/"""[\s\S]*?"""/g, '""').replace(/"(?:\\.|[^"\\])*"/g, '""');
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
