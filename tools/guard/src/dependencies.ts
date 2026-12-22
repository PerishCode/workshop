import { readFile } from "node:fs/promises";
import path from "node:path";
import { z } from "zod";
import { allows, type Config } from "./config.js";
import { exists, folders } from "./files.js";
import type { Issue } from "./issue.js";
import { groups } from "./packages/index.js";

const fields = ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"] as const;
const versions = z.record(z.string(), z.string()).optional();
const manifest = z.looseObject({
  dependencies: versions,
  devDependencies: versions,
  optionalDependencies: versions,
  peerDependencies: versions,
});

export async function dependencies(root: string, config: Config): Promise<Issue[]> {
  const manifests = [path.join(root, "package.json")];
  for (const group of groups) {
    for (const name of await folders(path.join(root, group))) {
      manifests.push(path.join(root, group, name, "package.json"));
    }
  }
  const issues: Issue[] = [];
  for (const abs of manifests) {
    if (!(await exists(abs))) continue;
    const file = path.relative(root, abs);
    let json: unknown;
    try {
      json = JSON.parse(await readFile(abs, "utf8"));
    } catch {
      issues.push({ file, rule: "dependency-version", message: "invalid JSON" });
      continue;
    }
    const result = manifest.safeParse(json);
    if (!result.success) {
      const [first] = result.error.issues;
      issues.push({ file, rule: "dependency-version", message: `${first.path.join(".")}: ${first.message}` });
      continue;
    }
    issues.push(...check(file, result.data, config));
  }
  return issues;
}

function check(file: string, data: z.output<typeof manifest>, config: Config): Issue[] {
  const issues: Issue[] = [];
  for (const field of fields) {
    for (const [dep, version] of Object.entries(data[field] ?? {})) {
      if (dep.startsWith("@workshop/") && !allows(config.layers.web, file, dep)) {
        issues.push({ file, rule: "web-layers", message: `${field} cannot include ${dep}` });
      }
      if (!config.dependencies.test(version)) {
        const message = `${field}.${dep} is "${version}"; must match guard.json dependencies`;
        issues.push({ file, rule: "dependency-version", message });
      }
    }
  }
  return issues;
}
