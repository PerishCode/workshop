import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { z } from "zod";
import { parse, raw } from "@/config";
import { packages } from "@/packages/index";

const defaults = await data(import.meta.url, "defaults.json", raw);
const demo = await data(import.meta.url, "demo.json", z.record(z.string(), z.string()));
const config = parse(JSON.stringify(defaults)).config!;
const limits = defaults.limits;

const within = (base: string, files: Record<string, string>) =>
  Object.fromEntries(Object.entries(files).map(([rel, content]) => [`${base}/${rel}`, content]));
const check = async (files: Record<string, string>) =>
  packages(
    await scratch({ "guard.json": JSON.stringify(defaults), ...within("tools/demo", demo), ...files }, "guard-"),
    config,
  );
const rules = async (files: Record<string, string>) => (await check(files)).map((issue) => issue.rule);

describe("packages: layout and imports", () => {
  it("accepts a well-formed package", async () => {
    expect(await check({})).toEqual([]);
  });

  it("checks libraries under packages/ and embeds/ with the same rules", async () => {
    const { ["bin/demo.mjs"]: bin, ...library } = demo;
    const files = {
      ...within("packages/lib", library),
      ...within("embeds/chrome", library),
      "packages/lib/src/badName.ts": "",
      "embeds/chrome/src/badName.ts": "",
    };
    expect(await rules(files)).toEqual(["file-name", "file-name"]);
  });

  it("requires the @ alias in tsconfig.tests.json", async () => {
    expect(
      await rules({ "tools/demo/tsconfig.tests.json": JSON.stringify({ compilerOptions: { allowJs: true } }) }),
    ).toEqual(["tests-alias"]);
  });

  it("rejects relative imports of source from tests, static or dynamic", async () => {
    const text = 'import { value } from "../src/index";\nawait import("../src/index");\n';
    expect(await rules({ "tools/demo/tests/bad.test.ts": text })).toEqual(["tests-import", "tests-import"]);
  });

  it("ignores import-like text inside strings", async () => {
    expect(
      await check({ "tools/demo/tests/strings.test.ts": "const text = 'import { x } from \"../src/index\";';\n" }),
    ).toEqual([]);
  });
});

describe("packages: names", () => {
  it("accepts single words and capitalized single-word types", async () => {
    const text =
      "export type Issue = { file: string };\nexport function check(root: string, { file }: Issue) { const out = [root, file]; return out; }\n";
    expect(await check({ "tools/demo/src/check.ts": text })).toEqual([]);
  });

  it.each([
    ["variable", "const repoRoot = 1;"],
    ["constant", "const MAX = 1;"],
    ["function", "function makeRepo() {}"],
    ["parameter", "function f(stateDir: string) {}"],
    ["type", "type InstallOptions = {};"],
    ["member", "type Options = { runGuard: boolean };"],
    ["class member", "class Box { innerValue = 1; }"],
    ["destructuring", "const { withFileTypes } = { withFileTypes: true };"],
  ])("rejects a multi-word %s", async (kind, text) => {
    expect(await rules({ "tools/demo/src/bad.ts": `${text}\n` })).toEqual(["identifier"]);
  });

  it("exempts imported names, property access, and object-literal keys", async () => {
    const text = [
      'import { readFile, mkdtemp as makeTemp } from "node:fs/promises";',
      "export async function load(dir: string) {",
      "  const entries = await readFile(dir, { encoding: 'utf8' });",
      "  process.exitCode = 0;",
      "  return { withFileTypes: true, entries, makeTemp };",
      "}",
    ].join("\n");
    expect(await check({ "tools/demo/src/load.ts": text })).toEqual([]);
  });
});

describe("packages: shape", () => {
  it(`rejects code files longer than ${limits.code} lines`, async () => {
    expect(await rules({ "tools/demo/src/long.ts": "export const value = 1;\n".repeat(limits.code + 1) })).toEqual([
      "file-length",
    ]);
  });

  it(`rejects directories with more than ${limits.children} entries`, async () => {
    const files: Record<string, string> = {};
    for (let index = 0; index <= limits.children; index++) files[`tools/demo/src/many/f${index}.ts`] = "";
    expect(await rules(files)).toEqual(["directory-size"]);
  });

  it(`rejects paths deeper than ${limits.depth} levels under src/`, async () => {
    expect(await rules({ "tools/demo/src/a/b/c/d.ts": "", "tools/demo/src/a/b/c/d/e.ts": "" })).toEqual(["path-depth"]);
  });

  it(`rejects code indented beyond ${limits.indent} levels`, async () => {
    const deep = `${"  ".repeat(limits.indent + 1)}export const x = 1;\n`;
    const fine = `${"  ".repeat(limits.indent)}export const x = 1;\n`;
    expect(await rules({ "tools/demo/src/deep.ts": deep, "tools/demo/src/fine.ts": fine })).toEqual(["indent"]);
  });

  it.each([
    "src/makeRepo.ts",
    "src/make-repo.ts",
    "src/repo.test.ts",
    "src/Sub/repo.ts",
    "tests/repo.spec.ts",
    "tests/makeRepo.test.ts",
    "tests/helper.ts",
  ])("rejects the file name %s", async (file) => {
    expect(await rules({ [`tools/demo/${file}`]: "" })).toEqual(["file-name"]);
  });

  it("accepts single-word files and nested single-word directories", async () => {
    expect(await rules({ "tools/demo/src/sub/repo.ts": "", "tools/demo/tests/repo.test.ts": "" })).toEqual([]);
  });

  it("reports code files left out of tsconfig.tests.json", async () => {
    const tests = { compilerOptions: { allowJs: true, paths: { "@/*": ["./src/*"] } }, include: ["src", "tests"] };
    expect(await rules({ "tools/demo/tsconfig.tests.json": JSON.stringify(tests) })).toEqual(["package-program"]);
  });
});
