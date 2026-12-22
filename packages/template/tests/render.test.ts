import { describe, expect, it } from "vitest";
import { entry, hardcoded, render, scripts } from "@/index";

const known = new Set(["ops"]);

describe("render", () => {
  it("uses skill-root paths in code and file-relative paths in links", () => {
    const text =
      "Run `node {{script:ops}} db` or see [ops]({{script:ops}}).\n```sh\nnode {{script:ops}} langfuse status\n```\n";
    expect(render(text, "references/infrastructure/database.md", known)).toBe(
      "Run `node scripts/ops/bin/ops.mjs db` or see [ops](../../scripts/ops/bin/ops.mjs).\n```sh\nnode scripts/ops/bin/ops.mjs langfuse status\n```\n",
    );
  });

  it("links from SKILL.md without a leading ./", () => {
    expect(render("[ops]({{script:ops}})", "SKILL.md", known)).toBe("[ops](scripts/ops/bin/ops.mjs)");
  });

  it("rejects tools that are not bound to the skill", () => {
    expect(() => render("`{{script:db}}`", "SKILL.md", known)).toThrow('no tool "db"');
  });
});

describe("scripts", () => {
  it("lists every referenced tool", () => {
    expect(scripts("{{script:ops}} and `{{script:db}}`")).toEqual(["ops", "db"]);
  });
});

describe("hardcoded", () => {
  it("flags literal script paths but not prose", () => {
    expect(hardcoded.test("node scripts/ops/bin/ops.mjs")).toBe(true);
    expect(hardcoded.test("[x](../scripts/ops)")).toBe(true);
    expect(hardcoded.test("these scripts run read-only")).toBe(false);
    expect(entry("ops")).toBe("scripts/ops/bin/ops.mjs");
  });
});
