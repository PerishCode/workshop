import { readFile } from "node:fs/promises";
import path from "node:path";
import type { Issue } from "../issue.js";

const uiroot = "packages/components/src/ui/";
const chartroot = "packages/chart/src/";
const uiindex = "packages/components/src/ui/index.ts";
const hexcolor = /#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})\b/i;
const rootfont = /\bhtml\b[^{]*\{[^}]*\bfont-size\s*:/is;
const componentfile = /^packages\/components\/src\/ui\/([a-z]+)\/([A-Z][A-Za-z0-9]*)\.svelte$/;

export async function presentation(root: string, files: string[]): Promise<Issue[]> {
  const issues: Issue[] = [];
  for (const file of files) {
    if (file.startsWith("packages/components/src/bone/")) {
      const text = await readFile(path.join(root, file), "utf8");
      if (/var\(\s*--/i.test(text))
        issues.push({ file, rule: "bone-isolation", message: "CSS variables are not allowed" });
    }
    if (file.startsWith(uiroot) || file.startsWith(chartroot)) issues.push(...(await inspectui(root, file)));
    if (!file.startsWith("apps/web/src/")) continue;
    if (/\.s?css$/.test(file)) issues.push({ file, rule: "web-style", message: "move styles to components" });
    if (!file.endsWith(".svelte")) continue;
    const text = await readFile(path.join(root, file), "utf8");
    const markup = text.replace(/<script(?=[\s>])[^>]*>[\s\S]*?<\/script\s*>/g, "").replace(/\{[^{}]*\}/g, "{}");
    const tags = markup.replace(/(=\s*)(?:"[^"]*"|'[^']*')/g, '$1""');
    if (/<style(?=[\s/>])|<[\w:.-]+\b[^<>]*?\sstyle\s*[:=]/.test(tags)) {
      issues.push({ file, rule: "web-style", message: "move styles to the UI package" });
    }
    const tag = /<(?!svelte:|(?:style|script)(?=[\s/>]))[a-z][\w:.-]*/.exec(tags);
    if (tag || /\{@html\b/.test(text))
      issues.push({ file, rule: "web-html", message: "use a component in place of " + (tag?.[0] ?? "raw HTML") });
  }
  if (files.includes(uiindex)) issues.push(...(await inspectrooms(root, files)));
  return issues;
}

async function inspectui(root: string, file: string): Promise<Issue[]> {
  if (!/\.(svelte|css|scss)$/.test(file)) return [];
  const text = await readFile(path.join(root, file), "utf8");
  const styles = file.endsWith(".svelte") ? extractstyles(text) : text;
  const cleaned = styles.replace(/\/\*[\s\S]*?\*\//g, "");
  const issues: Issue[] = [];
  if (hexcolor.test(cleaned)) {
    issues.push({ file, rule: "ui-tokens", message: "use tokens instead of hardcoded hex color" });
  }
  if (rootfont.test(cleaned)) {
    issues.push({ file, rule: "ui-root", message: "do not mutate root html font-size" });
  }
  return issues;
}

function extractstyles(text: string): string {
  const blocks: string[] = [];
  for (const match of text.matchAll(/<style(?=[\s>])[^>]*>([\s\S]*?)<\/style\s*>/gi)) {
    blocks.push(match[1]);
  }
  return blocks.join("\n");
}

async function inspectrooms(root: string, files: string[]): Promise<Issue[]> {
  const text = await readFile(path.join(root, uiindex), "utf8");
  const exported = parseexports(text);
  const mapped = parserooms(text);
  const present = parsepresent(files);
  const issues: Issue[] = [];
  if (!/export\s*\{\s*rooms\s+as\s+ROOMS\s*\}/.test(text)) {
    issues.push({ file: uiindex, rule: "ui-rooms", message: "missing ROOMS export" });
  }
  for (const [name, room] of present) {
    if (exported.get(name) !== room) {
      issues.push({ file: uiindex, rule: "ui-rooms", message: `${name} missing or mismatched export for ${room}` });
    }
    if (mapped.get(name) !== room) {
      issues.push({
        file: uiindex,
        rule: "ui-rooms",
        message: `${name} missing or mismatched ROOMS entry for ${room}`,
      });
    }
  }
  for (const [name, room] of exported) {
    if (!present.has(name)) {
      issues.push({ file: uiindex, rule: "ui-rooms", message: `${name} export has no component file in ${room}` });
    } else if (mapped.get(name) !== room) {
      issues.push({ file: uiindex, rule: "ui-rooms", message: `${name} export missing matching ROOMS entry` });
    }
  }
  for (const [name] of mapped) {
    if (!present.has(name) || !exported.has(name)) {
      issues.push({ file: uiindex, rule: "ui-rooms", message: `${name} in ROOMS has no matching component export` });
    }
  }
  return issues;
}

function parseexports(text: string): Map<string, string> {
  const map = new Map<string, string>();
  const pattern =
    /export\s*\{\s*default\s+as\s+([A-Z][A-Za-z0-9]*)\s*\}\s*from\s*["']\.\/([a-z]+)\/\1\.svelte["']\s*;/g;
  for (const match of text.matchAll(pattern)) map.set(match[1], match[2]);
  return map;
}

function parserooms(text: string): Map<string, string> {
  const map = new Map<string, string>();
  const block = text.match(/const\s+rooms\s*=\s*\{([\s\S]*?)\}\s*(?:as\s+const)?\s*;/)?.[1];
  if (!block) return map;
  for (const match of block.matchAll(/([A-Z][A-Za-z0-9]*)\s*:\s*["']([a-z]+)["']/g)) {
    map.set(match[1], match[2]);
  }
  return map;
}

function parsepresent(files: string[]): Map<string, string> {
  const map = new Map<string, string>();
  for (const file of files) {
    const match = componentfile.exec(file);
    if (match) map.set(match[2], match[1]);
  }
  return map;
}
