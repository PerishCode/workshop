import { rm } from "node:fs/promises";
import path from "node:path";
import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { load, parse, raw } from "@/config";

const defaults = await data(import.meta.url, "defaults.json", raw);
const problems = (input: unknown) => parse(JSON.stringify(input)).problems;

describe("config", () => {
  it("parses the defaults into patterns", () => {
    const { config, problems } = parse(JSON.stringify(defaults));
    expect(problems).toEqual([]);
    expect(config?.names.value.test("root")).toBe(true);
    expect(config?.dependencies.test("1.2.3")).toBe(true);
  });

  it("reports a missing guard.json as a violation", async () => {
    const root = await scratch({ "guard.json": "{}" }, "guard-");
    await rm(path.join(root, "guard.json"));
    expect((await load(root)).issues.map((issue) => issue.rule)).toEqual(["guard-config"]);
  });

  it("rejects unsupported versions", () => {
    expect(problems({ ...defaults, version: 1 })).toEqual(["version: unsupported version; expected 3"]);
  });

  it("requires a non-empty hint list for every rule and rejects unknown rules", () => {
    const { identifier, ...rest } = defaults.hints;
    expect(problems({ ...defaults, hints: { ...rest, typo: ["x"] } })).toEqual([
      "hints.identifier: Invalid input: expected array, received undefined",
      'hints: Unrecognized key: "typo"',
    ]);
    expect(problems({ ...defaults, hints: { ...defaults.hints, identifier: [] } })).toEqual([
      "hints.identifier: Too small: expected array to have >=1 items",
    ]);
  });

  it("rejects missing and unknown fields", () => {
    const { limits, ...rest } = defaults;
    expect(problems({ ...rest, extra: true })).toEqual([
      "limits: Invalid input: expected object, received undefined",
      'guard.json: Unrecognized key: "extra"',
    ]);
    expect(problems({ ...defaults, limits: { ...limits, lines: 1 } })).toEqual(['limits: Unrecognized key: "lines"']);
  });

  it("rejects wrong types and invalid patterns", () => {
    expect(problems({ ...defaults, dependencies: "(" })).toEqual(["dependencies: is not a valid regular expression"]);
    expect(problems({ ...defaults, files: { allowed: [1], required: [] } })).toEqual([
      "files.allowed.0: Invalid input: expected string, received number",
    ]);
    expect(problems({ ...defaults, limits: { ...defaults.limits, depth: 0 } })).toEqual([
      "limits.depth: Too small: expected number to be >0",
    ]);
  });

  it("rejects invalid JSON", () => {
    expect(parse("{").problems).toEqual(["invalid JSON"]);
  });
});
