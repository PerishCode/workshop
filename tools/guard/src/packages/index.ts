import path from "node:path";
import type { SourceFile } from "typescript/unstable/ast";
import { API } from "typescript/unstable/sync";
import type { Config } from "../config.js";
import { exists, folders, walk } from "../files.js";
import type { Issue } from "../issue.js";
import { alias } from "./imports.js";
import { comments } from "./comments.js";
import { imports } from "./imports.js";
import { names } from "./names.js";
import { shape } from "./shape.js";

export type Package = {
  root: string;
  dir: string;
  name: string;
  config: Config;
  rel: (target: string) => string;
};

export type Source = {
  file: string;
  tree: SourceFile;
  scanned: boolean;
};

export const scanned = ["src", "tests", "bin"];

export const groups = ["tools", "packages", "apps", "embeds"];

export async function packages(root: string, config: Config): Promise<Issue[]> {
  const issues: Issue[] = [];
  const api = new API({ cwd: root });
  try {
    for (const group of groups) {
      for (const name of await folders(path.join(root, group))) {
        if (group === "apps" && name !== "web") continue;
        const dir = path.join(root, group, name);
        const pkg: Package = { root, dir, name, config, rel: (target) => path.relative(root, target) };
        issues.push(...(await alias(pkg)), ...(await shape(pkg)));
        const { sources, missing } = await parse(api, pkg);
        issues.push(...missing, ...imports(pkg, sources), ...names(pkg, sources), ...comments(pkg, sources));
      }
    }
  } finally {
    api.close();
  }
  return issues;
}

async function parse(api: API, pkg: Package): Promise<{ sources: Source[]; missing: Issue[] }> {
  const config = path.join(pkg.dir, "tsconfig.tests.json");
  if (!(await exists(config))) return { sources: [], missing: [] };
  const program = api.updateSnapshot({ openProject: config }).getProject(config)?.program;
  const sources: Source[] = [];
  const missing: Issue[] = [];
  for (const file of await walk(pkg.dir)) {
    if (!/\.[cm]?[jt]sx?$/.test(file)) continue;
    const abs = path.join(pkg.dir, file);
    const tree = program?.getSourceFile(abs);
    if (tree) sources.push({ file: abs, tree, scanned: scanned.includes(file.split(path.sep)[0]) });
    else missing.push({ file: pkg.rel(abs), rule: "package-program", message: "not included by tsconfig.tests.json" });
  }
  return { sources, missing };
}
