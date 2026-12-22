import { readFile } from "node:fs/promises";
import path from "node:path";
import { z } from "zod";
import { exists } from "../files.js";
import type { Issue } from "../issue.js";
import type { Package } from "./index.js";

const tsconfig = z.looseObject({
  compilerOptions: z.looseObject({ paths: z.record(z.string(), z.array(z.string())).optional() }).optional(),
});

export async function alias(pkg: Package): Promise<Issue[]> {
  const abs = path.join(pkg.dir, "tsconfig.tests.json");
  if (!(await exists(abs))) return [];
  const file = pkg.rel(abs);
  let json: unknown;
  try {
    json = JSON.parse(await readFile(abs, "utf8"));
  } catch {
    return [{ file, rule: "tests-alias", message: "must be plain JSON" }];
  }
  const result = tsconfig.safeParse(json);
  const targets = result.success ? (result.data.compilerOptions?.paths?.["@/*"] ?? []) : [];
  if (!targets.some((target) => target.replace(/^\.\//, "") === "src/*")) {
    return [{ file, rule: "tests-alias", message: 'compilerOptions.paths must map "@/*" to "src/*"' }];
  }
  return [];
}
