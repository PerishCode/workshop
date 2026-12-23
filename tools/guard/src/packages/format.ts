import { spawnSync } from "node:child_process";
import { realpath } from "node:fs/promises";
import { createRequire } from "node:module";
import path from "node:path";
import type { Issue } from "../issue.js";

const loader = createRequire(import.meta.url);
const report = /^::error [^:]*file=([^,]+),[^:]*::/;

export async function format(root: string, files: string[]): Promise<Issue[]> {
  const base = await realpath(root);
  const issues: Issue[] = [];
  if (files.includes("rustfmt.toml")) issues.push(...rust(base, files));
  if (files.includes("biome.json")) issues.push(...biome(base));
  if (files.some((file) => /^clients\/[^/]+\/\.swift-format$/.test(file))) issues.push(...swift(base, files));
  return issues;
}

function swift(base: string, files: string[]): Issue[] {
  const sources = files.filter((file) => /^clients\/[^/]+\//.test(file) && file.endsWith(".swift"));
  if (sources.length === 0) return [];
  const result = spawnSync(
    "swift",
    [
      "format",
      "lint",
      "--configuration",
      path.join(
        base,
        "clients",
        files.find((file) => /^clients\/[^/]+\/\.swift-format$/.test(file))!.split("/")[1],
        ".swift-format",
      ),
      ...sources,
    ],
    { cwd: base, encoding: "utf8" },
  );
  if (result.error || result.status === 0) return [];
  return sources.map((file) => ({ file, rule: "format", message: "not formatted by swift-format" }));
}

function rust(base: string, files: string[]): Issue[] {
  const sources = files.filter((file) => file.endsWith(".rs"));
  if (sources.length === 0) return [];
  const config = path.join(base, "rustfmt.toml");
  const args = ["--config-path", config, "--check", "-l", ...sources];
  const result = spawnSync("rustfmt", args, { cwd: base, encoding: "utf8" });
  if (result.error) return [{ file: "rustfmt.toml", rule: "format", message: result.error.message }];
  if (result.status === 0) return [];
  const listed = result.stdout
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  if (listed.length === 0) {
    const message = result.stderr.trim() || "rustfmt check failed";
    return [{ file: "rustfmt.toml", rule: "format", message }];
  }
  return [...new Set(listed)].map((target) => ({
    file: relative(base, target),
    rule: "format",
    message: "not formatted by rustfmt",
  }));
}

function biome(base: string): Issue[] {
  const pkg = path.dirname(loader.resolve("@biomejs/biome/package.json"));
  const bin = path.join(pkg, "bin", "biome");
  const args = [bin, "format", "--config-path", base, "--reporter=github", "--max-diagnostics=none", base];
  const result = spawnSync(process.execPath, args, { cwd: base, encoding: "utf8" });
  if (result.error) return [{ file: "biome.json", rule: "format", message: result.error.message }];
  if (result.status === 0) return [];
  const found = new Set<string>();
  for (const line of result.stdout.split("\n")) {
    const match = report.exec(line);
    if (match) found.add(relative(base, match[1]));
  }
  if (found.size === 0) {
    const message = result.stderr.trim() || "biome format check failed";
    return [{ file: "biome.json", rule: "format", message }];
  }
  return [...found].sort().map((file) => ({ file, rule: "format", message: "not formatted by biome" }));
}

function relative(base: string, target: string): string {
  const rel = path.isAbsolute(target) ? path.relative(base, target) : target;
  return rel.split(path.sep).join("/");
}
