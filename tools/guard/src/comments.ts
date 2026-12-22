import { readFile } from "node:fs/promises";
import path from "node:path";
import type { Issue } from "./issue.js";

const operators = new Set([
  "(",
  "[",
  "{",
  ",",
  ";",
  ":",
  "=",
  "!",
  "&",
  "|",
  "?",
  "+",
  "-",
  "*",
  "%",
  "^",
  "~",
  "<",
  ">",
  "/",
]);

const keywords = new Set([
  "return",
  "throw",
  "case",
  "else",
  "do",
  "in",
  "of",
  "typeof",
  "void",
  "delete",
  "await",
  "yield",
]);

export async function comments(root: string, files: string[]): Promise<Issue[]> {
  const issues: Issue[] = [];
  for (const file of files) {
    const kind = classify(file);
    if (!kind) continue;
    const text = await readFile(path.join(root, file), "utf8");
    const found = detect(kind, text);
    if (found) issues.push({ file, rule: "comment", message: "comments are not allowed" });
  }
  return issues;
}

function classify(file: string): "markup" | "hash" | "style" | "svelte" | undefined {
  if (file.endsWith(".md") || file.endsWith(".html")) return "markup";
  if (file.endsWith(".svelte")) return "svelte";
  if (file.endsWith(".css") || file.endsWith(".scss")) return "style";
  if (/\.ya?ml$/.test(file) || path.basename(file) === ".gitignore" || file.startsWith(".githooks/")) return "hash";
  return undefined;
}

function detect(kind: "markup" | "hash" | "style" | "svelte", text: string): boolean {
  if (kind === "markup") return text.includes("<!--");
  if (kind === "hash") return hashed(text);
  if (kind === "style") return css(text);
  return svelte(text);
}

function hashed(text: string): boolean {
  return text
    .split("\n")
    .some((row, index) => row.trimStart().startsWith("#") && !(index === 0 && row.startsWith("#!")));
}

function svelte(text: string): boolean {
  const scripts = /<script(?=[\s>])[^>]*>([\s\S]*?)<\/script\s*>/gi;
  for (const match of text.matchAll(scripts)) {
    if (scan(match[1], 0, false).hit) return true;
  }
  const styles = /<style(?=[\s>])[^>]*>([\s\S]*?)<\/style\s*>/gi;
  for (const match of text.matchAll(styles)) {
    if (css(match[1])) return true;
  }
  const markup = text
    .replace(/<script(?=[\s>])[^>]*>[\s\S]*?<\/script\s*>/gi, "")
    .replace(/<style(?=[\s>])[^>]*>[\s\S]*?<\/style\s*>/gi, "")
    .replace(/(=\s*)(?:"[^"]*"|'[^']*')/g, '$1""');
  return markup.includes("<!--");
}

function css(text: string): boolean {
  let index = 0;
  while (index < text.length) {
    const char = text[index];
    if (char === "'" || char === '"') {
      index = quoted(text, index, char);
      continue;
    }
    if (char === "/" && text[index + 1] === "*") return true;
    index += 1;
  }
  return false;
}

function scan(text: string, start: number, brace: boolean): { hit: boolean; end: number } {
  let index = start;
  let depth = 0;
  let ready = true;
  while (index < text.length) {
    const char = text[index];
    const next = text[index + 1];
    if (char === "'" || char === '"') {
      index = quoted(text, index, char);
      ready = false;
      continue;
    }
    if (char === "`") {
      const result = template(text, index + 1);
      if (result.hit) return result;
      index = result.end;
      ready = false;
      continue;
    }
    if (char === "/" && (next === "/" || next === "*")) return { hit: true, end: index };
    if (char === "/" && ready) {
      index = regex(text, index);
      ready = false;
      continue;
    }
    if (brace && char === "{") depth += 1;
    if (brace && char === "}") {
      if (depth === 0) return { hit: false, end: index + 1 };
      depth -= 1;
    }
    if (!/\s/.test(char)) ready = allows(text, index);
    index += 1;
  }
  return { hit: false, end: index };
}

function template(text: string, start: number): { hit: boolean; end: number } {
  let index = start;
  while (index < text.length) {
    const char = text[index];
    if (char === "\\") {
      index += 2;
      continue;
    }
    if (char === "`") return { hit: false, end: index + 1 };
    if (char === "$" && text[index + 1] === "{") {
      const inner = scan(text, index + 2, true);
      if (inner.hit) return inner;
      index = inner.end;
      continue;
    }
    index += 1;
  }
  return { hit: false, end: index };
}

function quoted(text: string, start: number, quote: string): number {
  let index = start + 1;
  while (index < text.length) {
    const char = text[index];
    if (char === "\\") index += 2;
    else if (char === quote) return index + 1;
    else index += 1;
  }
  return index;
}

function regex(text: string, start: number): number {
  let index = start + 1;
  let group = false;
  while (index < text.length) {
    const char = text[index];
    if (char === "\\") {
      index += 2;
      continue;
    }
    if (char === "[") group = true;
    else if (char === "]") group = false;
    else if (char === "/" && !group) return index + 1;
    else if (char === "\n") return index + 1;
    index += 1;
  }
  return index;
}

function allows(text: string, index: number): boolean {
  const char = text[index];
  if (operators.has(char)) return true;
  if (!/[A-Za-z0-9_$]/.test(char)) return false;
  const next = text[index + 1] ?? "";
  if (/[A-Za-z0-9_$]/.test(next)) return false;
  const head = text.slice(0, index + 1).match(/[A-Za-z0-9_$]+$/)?.[0] ?? "";
  return keywords.has(head);
}
