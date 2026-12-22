import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { parse, raw } from "@/config";
import { skills } from "@/skills/index";

const defaults = await data(import.meta.url, "defaults.json", raw);
const config = parse(JSON.stringify(defaults)).config!;
const repo = (files: Record<string, string>) => scratch({ "guard.json": JSON.stringify(defaults), ...files }, "guard-");
const skill = (name: string, body = "") =>
  `---\nname: ${name}\ndescription: Use when testing.\n---\n\n# ${name}\n${body}`;

const limit = defaults.limits.markdown;
const issues = async (files: Record<string, string>) => skills(await repo(files), config);
const rules = async (files: Record<string, string>) => (await issues(files)).map((issue) => issue.rule);

describe("skills", () => {
  it("accepts a well-formed skill", async () => {
    const files = {
      "skills/demo/SKILL.md": skill("demo", "See [a](references/a.md).\n"),
      "skills/demo/references/a.md": "Back to [entry](../SKILL.md) and [b](b.md).\n",
      "skills/demo/references/b.md": "Leaf.\n",
    };
    expect(await issues(files)).toEqual([]);
  });

  it("requires frontmatter name to match the directory", async () => {
    expect(await rules({ "skills/demo/SKILL.md": skill("other") })).toContain("skill-frontmatter");
  });

  it("requires a description", async () => {
    expect(await rules({ "skills/demo/SKILL.md": "---\nname: demo\n---\n" })).toContain("skill-frontmatter");
  });

  it(`rejects markdown longer than ${limit} lines`, async () => {
    expect(await rules({ "skills/demo/SKILL.md": skill("demo", "line\n".repeat(limit)) })).toContain("markdown-length");
  });

  it("rejects broken relative links but ignores external ones", async () => {
    const found = await issues({
      "skills/demo/SKILL.md": skill("demo", "[x](references/missing.md) [y](https://example.com)\n"),
    });
    expect(found.map((issue) => issue.message)).toEqual(["broken link: references/missing.md"]);
  });

  it("accepts script placeholders for tools bound to the skill and rejects them in other skills", async () => {
    const files = {
      "skills/acme.ops/SKILL.md": skill(
        "acme.ops",
        "Run `node {{script:ops}} status` or open [ops]({{script:ops}}). See [guide](references/ops/index.md).\n",
      ),
      "skills/acme.ops/references/ops/index.md": "Run `node {{script:ops}} status`.\n",
      "skills/workshop/SKILL.md": skill("workshop", "Run `node {{script:ops}} status`.\n"),
      "tools/ops/package.json": JSON.stringify({ name: "ops", skill: "acme.ops" }),
    };
    const found = await issues(files);
    expect(found.map((issue) => `${issue.rule} ${issue.file}`)).toEqual(["skill-script skills/workshop/SKILL.md"]);
  });

  it("rejects placeholders for unbound tools and literal script paths", async () => {
    const files = {
      "skills/demo/SKILL.md": skill("demo", "Run `node {{script:ops}} status`.\n"),
      "skills/demo/references/a.md": "Run `node scripts/ops/bin/ops.mjs`.\n",
    };
    const found = await issues({
      ...files,
      "skills/demo/SKILL.md": files["skills/demo/SKILL.md"] + "See [a](references/a.md).\n",
    });
    expect(found.map((issue) => `${issue.rule} ${issue.file}`)).toEqual([
      "skill-script skills/demo/SKILL.md",
      "skill-script skills/demo/references/a.md",
    ]);
  });

  it("rejects references unreachable from SKILL.md", async () => {
    expect(await rules({ "skills/demo/SKILL.md": skill("demo"), "skills/demo/references/a.md": "x\n" })).toContain(
      "skill-orphan",
    );
  });

  it("follows links into nested references", async () => {
    const files = {
      "skills/demo/SKILL.md": skill("demo", "See [a](references/topic/a.md).\n"),
      "skills/demo/references/topic/a.md": "Then [b](../deep/b.md).\n",
      "skills/demo/references/deep/b.md": "Leaf.\n",
      "skills/demo/references/deep/c.md": "Orphan.\n",
    };
    expect((await issues(files)).map((issue) => `${issue.rule} ${issue.file}`)).toEqual([
      "skill-orphan skills/demo/references/deep/c.md",
    ]);
  });
});
