import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { raw } from "@/config";
import { binding, bound } from "@/skills/binding";

const defaults = await data(import.meta.url, "defaults.json", raw);
const skill = "---\nname: ops\ndescription: Use when testing.\n---\n";
const manifest = (fields: Record<string, unknown>) => JSON.stringify({ name: "x", ...fields });
const repo = (files: Record<string, string>) =>
  scratch({ "guard.json": JSON.stringify(defaults), "skills/ops/SKILL.md": skill, ...files }, "guard-");

describe("binding", () => {
  it("accepts a dependency-free tool bound to an existing skill including dotted names", async () => {
    const root = await repo({
      "skills/acme.ops/SKILL.md": "---\nname: acme.ops\ndescription: Use when testing.\n---\n",
      "tools/ops/package.json": manifest({ skill: "acme.ops", devDependencies: { vitest: "5.0.5" } }),
    });
    expect(await binding(root)).toEqual([]);
    expect(await bound(root)).toEqual(new Map([["acme.ops", new Set(["ops"])]]));
  });

  it("rejects a binding to a missing skill", async () => {
    const root = await repo({ "tools/ops/package.json": manifest({ skill: "gone" }) });
    expect((await binding(root)).map((issue) => issue.message)).toEqual(['skill "gone" does not exist']);
  });

  it("rejects runtime dependencies, which the merged snapshot cannot carry", async () => {
    const root = await repo({ "tools/ops/package.json": manifest({ skill: "ops", dependencies: { zod: "4.6.7" } }) });
    expect((await binding(root)).map((issue) => issue.rule)).toEqual(["skill-binding"]);
  });

  it("only lets tools bind", async () => {
    const root = await repo({ "packages/lib/package.json": manifest({ skill: "ops" }) });
    expect((await binding(root)).map((issue) => issue.message)).toEqual(["only tools/ packages can bind to a skill"]);
  });
});
