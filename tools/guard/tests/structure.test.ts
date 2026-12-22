import { readFile } from "node:fs/promises";
import { data } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { parse, raw } from "@/config";
import { compile, structure } from "@/structure";

const defaults = await data(import.meta.url, "defaults.json", raw);
const check = (files: string[], allowed: string[], required: string[] = []) =>
  structure(parse(JSON.stringify({ ...defaults, files: { allowed, required } })).config!, files);

describe("compile", () => {
  it("matches one segment with * and any depth with **", () => {
    expect(compile("src/*.ts").test("src/index.ts")).toBe(true);
    expect(compile("src/*.ts").test("src/a/index.ts")).toBe(false);
    expect(compile("src/**/*.ts").test("src/index.ts")).toBe(true);
    expect(compile("src/**/*.ts").test("src/a/b/index.ts")).toBe(true);
    expect(compile("src/**").test("src")).toBe(false);
    expect(compile("src/**").test("src/a/b")).toBe(true);
  });

  it("requires repeated placeholders to match the same value", () => {
    expect(compile("tools/{pkg}/bin/{pkg}.mjs").test("tools/guard/bin/guard.mjs")).toBe(true);
    expect(compile("tools/{pkg}/bin/{pkg}.mjs").test("tools/guard/bin/install.mjs")).toBe(false);
  });

  it("treats other characters literally", () => {
    expect(compile("a.md").test("aXmd")).toBe(false);
  });
});

describe("structure", () => {
  it("rejects files outside the allowed patterns", () => {
    const issues = check(["AGENTS.md", "README.md", "skills/demo/notes.md"], ["AGENTS.md", "skills/{skill}/SKILL.md"]);
    expect(issues.map((issue) => issue.file)).toEqual(["README.md", "skills/demo/notes.md"]);
  });

  it("requires each placeholder binding to have its files", () => {
    const files = ["tools/guard/bin/guard.mjs", "tools/guard/src/index.ts", "tools/install/src/index.ts"];
    const issues = check(files, ["tools/**"], ["tools/{pkg}/bin/{pkg}.mjs", "tools/{pkg}/src/**"]);
    expect(issues.map((issue) => issue.file)).toEqual(["tools/install/bin/install.mjs"]);
  });

  it("allows nested references under the default layout", () => {
    const files = [
      "skills/demo/SKILL.md",
      "skills/demo/references/a.md",
      "skills/demo/references/topic/b.md",
      "skills/demo/notes.md",
    ];
    expect(check(files, defaults.files.allowed).map((issue) => issue.file)).toEqual(["skills/demo/notes.md"]);
  });

  it("requires literal paths", () => {
    expect(check([], ["**"], ["AGENTS.md"]).map((issue) => issue.file)).toEqual(["AGENTS.md"]);
  });

  it("requires all application layers and rejects forbidden root and web files", async () => {
    const config = parse(await readFile(new URL("../../../guard.json", import.meta.url), "utf8")).config!;
    const files = ["CLAUDE.md", "apps/web/src/main.css", "apps/web/src/theme/base.scss"];
    const issues = structure(config, files);
    expect(issues.filter((issue) => issue.message.startsWith("forbidden")).map((issue) => issue.file)).toEqual(files);
    expect(issues.map((issue) => issue.file)).toEqual(
      expect.arrayContaining([
        "apps/web/index.html",
        "apps/api/Cargo.toml",
        "apps/cli/Cargo.toml",
        "crates/core/Cargo.toml",
        "packages/components/package.json",
        "packages/chart/package.json",
      ]),
    );
  });

  it("allows multiple skills including dotted names, requires each skill entry, and rejects nested skill entries", async () => {
    const config = parse(await readFile(new URL("../../../guard.json", import.meta.url), "utf8")).config!;
    config.files.required = config.files.required.filter((pattern) => pattern.startsWith("skills/"));
    const files = [
      "AGENTS.md",
      "guard.json",
      "skills/acme.ops/references/ops/index.md",
      "skills/acme.ops/references/ops/SKILL.md",
      "skills/workshop/references/delivery/workbench.md",
      "skills/workshop/references/delivery/SKILL.md",
    ];
    expect(structure(config, files).map((issue) => issue.file)).toEqual([
      "skills/acme.ops/references/ops/SKILL.md",
      "skills/workshop/references/delivery/SKILL.md",
      "skills/workshop/SKILL.md",
      "skills/acme.ops/SKILL.md",
      "skills/workshop/SKILL.md",
    ]);
    expect(
      structure(config, [
        files[0]!,
        files[1]!,
        files[2]!,
        files[4]!,
        "skills/workshop/SKILL.md",
        "skills/acme.ops/SKILL.md",
      ]),
    ).toEqual([]);
  });

  it("allows the embeds/chrome MV3 layout and rejects unapproved embed files", async () => {
    const config = parse(await readFile(new URL("../../../guard.json", import.meta.url), "utf8")).config!;
    config.files.required = config.files.required.filter((pattern) => pattern.startsWith("embeds/"));
    const valid = [
      "embeds/chrome/package.json",
      "embeds/chrome/tsconfig.json",
      "embeds/chrome/tsconfig.tests.json",
      "embeds/chrome/vite.config.ts",
      "embeds/chrome/vitest.config.ts",
      "embeds/chrome/public/manifest.json",
      "embeds/chrome/public/popup.html",
      "embeds/chrome/public/icon16.png",
      "embeds/chrome/public/icon32.png",
      "embeds/chrome/public/icon48.png",
      "embeds/chrome/public/icon128.png",
      "embeds/chrome/src/background.ts",
      "embeds/chrome/src/popup.css",
      "embeds/chrome/tests/protocol.test.ts",
    ];
    expect(structure(config, valid)).toEqual([]);
    expect(structure(config, [...valid, "embeds/chrome/public/script.js"]).map((issue) => issue.file)).toEqual([
      "embeds/chrome/public/script.js",
    ]);
  });

  it("allows web png icons and site.webmanifest in apps/web/public", async () => {
    const config = parse(await readFile(new URL("../../../guard.json", import.meta.url), "utf8")).config!;
    config.files.required = config.files.required.filter((pattern) => pattern.startsWith("apps/web/"));
    const valid = [
      "apps/web/package.json",
      "apps/web/tsconfig.json",
      "apps/web/tsconfig.tests.json",
      "apps/web/vite.config.ts",
      "apps/web/vitest.config.ts",
      "apps/web/index.html",
      "apps/web/public/favicon.svg",
      "apps/web/public/icon32.png",
      "apps/web/public/apple.png",
      "apps/web/public/icon192.png",
      "apps/web/public/icon512.png",
      "apps/web/public/site.webmanifest",
      "apps/web/src/main.ts",
      "apps/web/src/App.svelte",
      "apps/web/tests/app.test.ts",
    ];
    expect(structure(config, valid)).toEqual([]);
    expect(structure(config, [...valid, "apps/web/public/extra.txt"]).map((issue) => issue.file)).toEqual([
      "apps/web/public/extra.txt",
    ]);
  });
});
