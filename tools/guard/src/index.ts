import path from "node:path";
import { binding } from "./skills/binding.js";
import { comments } from "./comments.js";
import { type Config, load } from "./config.js";
import { dependencies } from "./dependencies.js";
import { list } from "./files.js";
import type { Issue } from "./issue.js";
import { format } from "./packages/format.js";
import { swift } from "./packages/swift.js";
import { packages } from "./packages/index.js";
import { rust } from "./packages/rust.js";
import { presentation } from "./packages/web.js";
import { skills } from "./skills/index.js";
import { structure } from "./structure.js";

export type { Issue } from "./issue.js";

export type Options = { strict?: boolean };

export async function guard(root: string, options: Options = {}): Promise<{ issues: Issue[]; config?: Config }> {
  const { config, issues } = await load(root);
  if (!config) return { issues };
  const files = await list(root);
  return {
    config,
    issues: [
      ...structure(config, files),
      ...(await comments(root, files)),
      ...(await skills(root, config)),
      ...(await binding(root)),
      ...(await rust(root, files, config)),
      ...(await swift(root, files, config, options.strict)),
      ...(await presentation(root, files)),
      ...(await packages(root, config)),
      ...(await dependencies(root, config)),
      ...(await format(root, files)),
    ],
  };
}

export function render(issues: Issue[], hints: Record<string, string[]> = {}): string[] {
  const out = issues.map((issue) => `${issue.file}: [${issue.rule}] ${issue.message}`);
  const seen = [...new Set(issues.map((issue) => issue.rule))];
  const advice = seen.filter((rule) => hints[rule]?.length);
  if (advice.length > 0) {
    out.push("", "hints:");
    for (const rule of advice) {
      const count = issues.filter((issue) => issue.rule === rule).length;
      out.push(`  [${rule}] × ${count}`, ...hints[rule].map((hint) => `    - ${hint}`));
    }
  }
  out.push("", `guard: ${issues.length} issue(s)`);
  return out;
}

export async function main(argv: string[], fallback: string): Promise<number> {
  const strict = argv.includes("--strict-macos");
  const args = argv.filter((arg) => arg !== "--strict-macos");
  const root = path.resolve(args[0] ?? fallback);
  const { issues, config } = await guard(root, { strict });
  if (issues.length === 0) {
    console.log("guard: ok");
    return 0;
  }
  console.error(render(issues, config?.hints).join("\n"));
  return 1;
}
