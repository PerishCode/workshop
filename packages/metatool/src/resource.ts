import { readFile, stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { z } from "zod";

export async function root(url: string): Promise<string> {
  const start = path.dirname(fileURLToPath(url));
  let dir = start;
  while (true) {
    try {
      await stat(path.join(dir, "package.json"));
      return dir;
    } catch {
      const parent = path.dirname(dir);
      if (parent === dir) throw new Error(`no package.json above ${start}`);
      dir = parent;
    }
  }
}

export async function resource(url: string, name: string): Promise<string> {
  return readFile(path.join(await root(url), "resources", name), "utf8");
}

export async function data<T extends z.ZodType>(url: string, name: string, schema: T): Promise<z.output<T>> {
  return schema.parse(JSON.parse(await resource(url, name)));
}
