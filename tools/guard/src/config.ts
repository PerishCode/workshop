import { readFile } from "node:fs/promises";
import path from "node:path";
import { z } from "zod";
import { exists } from "./files.js";
import { advised, type Issue } from "./issue.js";

const regex = z.string().refine(valid, { error: "is not a valid regular expression" });
const layer = z.record(regex, regex);
const count = z.number().int().positive();
const macos = z.strictObject({
  root: z.array(z.string()),
  targets: z.array(z.string()),
  children: count,
  lines: z.record(z.string(), count),
  dag: z.record(z.string(), z.array(z.string())),
  legacy: z.array(z.string()),
  bridge: z.strictObject({
    tokens: z.array(z.string()),
    allow: z.array(z.string()),
  }),
});
const swift = z.strictObject({
  view: count,
  code: count,
  indent: count,
  children: count,
  depth: count,
  file: regex,
  macos,
});

export const raw = z.strictObject({
  version: z.literal(3, { error: "unsupported version; expected 3" }),
  files: z.strictObject({
    allowed: z.array(z.string()),
    required: z.array(z.string()),
    forbidden: z.array(z.string()).default([]),
  }),
  limits: z.strictObject({ markdown: count, code: count, indent: count, children: count, depth: count }),
  swift,
  names: z.strictObject({ value: regex, type: regex }),
  dependencies: regex,
  layers: z.strictObject({ rust: layer, web: layer }),
  hints: z.record(z.enum(advised), z.array(z.string()).min(1)),
});

export const schema = raw.transform((input) => ({
  ...input,
  names: { value: new RegExp(input.names.value), type: new RegExp(input.names.type) },
  swift: { ...input.swift, file: new RegExp(input.swift.file) },
  dependencies: new RegExp(input.dependencies),
}));

export type Config = z.output<typeof schema>;

export function allows(layers: Record<string, string>, file: string, target: string): boolean {
  const dir = path.dirname(file);
  for (const [pattern, allowed] of Object.entries(layers)) {
    if (new RegExp(pattern).test(dir)) return new RegExp(allowed).test(target);
  }
  return true;
}

export async function load(root: string): Promise<{ config?: Config; issues: Issue[] }> {
  const file = path.join(root, "guard.json");
  if (!(await exists(file)))
    return { issues: [{ file: "guard.json", rule: "guard-config", message: "missing guard.json" }] };
  const { config, problems } = parse(await readFile(file, "utf8"));
  return { config, issues: problems.map((message): Issue => ({ file: "guard.json", rule: "guard-config", message })) };
}

export function parse(text: string): { config?: Config; problems: string[] } {
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    return { problems: ["invalid JSON"] };
  }
  const result = schema.safeParse(json);
  if (result.success) return { config: result.data, problems: [] };
  return { problems: result.error.issues.map((issue) => `${issue.path.join(".") || "guard.json"}: ${issue.message}`) };
}

function valid(source: string): boolean {
  try {
    new RegExp(source);
    return true;
  } catch {
    return false;
  }
}
