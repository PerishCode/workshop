import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { schema } from "@/config";
import { rust } from "@/packages/rust";

const config = await data(import.meta.url, "defaults.json", schema);
const check = async (files: Record<string, string>) => rust(await scratch(files, "guard-"), Object.keys(files), config);

describe("rust-shape", () => {
  it("bounds names, lines, depth and sibling count", async () => {
    const files: Record<string, string> = {
      "apps/cli/tests/Bad.rs": "",
      "apps/api/src/a/b/c/d/main.rs": "",
      "crates/store/src/lib.rs": "\n".repeat(config.limits.code + 1),
    };
    for (let i = 0; i < 11; i++) files["crates/core/tests/t" + i + ".rs"] = "";
    expect((await check(files)).map(({ file, rule }) => [file, rule])).toEqual([
      ["apps/cli/tests/Bad.rs", "rust-shape"],
      ["apps/api/src/a/b/c/d/main.rs", "rust-shape"],
      ["crates/store/src/lib.rs", "rust-shape"],
      ["crates/core/tests", "rust-shape"],
    ]);
  });

  it("rejects Rust lines indented beyond the limit", async () => {
    const deep = " ".repeat((config.limits.indent + 1) * 4) + "let x = 1;\n";
    expect((await check({ "crates/core/src/lib.rs": deep })).map((issue) => issue.rule)).toEqual(["indent"]);
    const fine = " ".repeat(config.limits.indent * 4) + "let x = 1;\n";
    expect(await check({ "crates/core/src/lib.rs": fine })).toEqual([]);
  });
});

describe("rust-comments", () => {
  it("ignores strings, raw strings and character literals", async () => {
    const text = String.raw`let s = "\"https://x"; let r = br##"a"# /* b */"##; let c = '"';`;
    expect(await check({ "crates/core/src/lib.rs": text })).toEqual([]);
  });

  it.each(["// line", "/* block */", "let c = '\"'; // line", 'let r = r#"//"#; /* block */'])(
    "rejects %s",
    async (text) => {
      expect((await check({ "apps/api/tests/check.rs": text })).map((issue) => issue.rule)).toEqual(["rust-comments"]);
    },
  );
});

describe("rust-layers", () => {
  it("checks renamed, inherited and development dependencies with Cargo", async () => {
    const files: Record<string, string> = {
      "Cargo.toml":
        '[workspace]\nmembers = ["apps/*", "crates/*"]\n[workspace.dependencies]\nworkshop-core = { path = "crates/core" }',
    };
    const add = (dir: string, name: string, deps: string) => {
      files[dir + "/src/lib.rs"] = "";
      files[dir + "/Cargo.toml"] = '[package]\nname = "' + name + '"\nversion = "0.1.0"\n[dev-dependencies]\n' + deps;
    };
    add("crates/core", "workshop-core", 'alias = { package = "workshop-store", path = "../store" }');
    add("crates/store", "workshop-store", 'workshop-tls = { path = "../tls" }');
    add("crates/tls", "workshop-tls", "workshop-core.workspace = true");
    add("apps/api", "workshopd", 'workshop = { path = "../cli" }');
    add("apps/cli", "workshop", "workshop-core.workspace = true");
    const issues = await check(files);
    expect(issues.map((issue) => issue.rule)).toEqual(Array(3).fill("rust-layers"));
    expect(issues.map((issue) => issue.file).sort()).toEqual([
      "apps/api/Cargo.toml",
      "crates/core/Cargo.toml",
      "crates/store/Cargo.toml",
    ]);
  });

  it("isolates apps/lathe from workspace crates", async () => {
    const rules = {
      "^apps/(api|cli)$": "^crates/[^/]+$",
      "^apps/lathe$": "(?!)",
      "^crates/core$": "(?!)",
      "^crates/[^/]+$": "^crates/core$",
    };
    const layered = {
      ...config,
      layers: { ...config.layers, rust: rules },
    };
    const files: Record<string, string> = {
      "Cargo.toml":
        '[workspace]\nmembers = ["apps/lathe", "crates/*"]\n[workspace.dependencies]\nworkshop-core = { path = "crates/core" }\n',
      "crates/core/src/lib.rs": "",
      "crates/core/Cargo.toml": '[package]\nname = "workshop-core"\nversion = "0.1.0"\n',
      "crates/runtime/src/lib.rs": "",
      "crates/runtime/Cargo.toml":
        '[package]\nname = "workshop-runtime"\nversion = "0.1.0"\n[dependencies]\nworkshop-core.workspace = true\n',
      "apps/lathe/src/lib.rs": "",
      "apps/lathe/Cargo.toml":
        '[package]\nname = "lathe"\nversion = "0.1.0"\n[dependencies]\nworkshop-runtime = { path = "../../crates/runtime" }\n',
    };
    const issues = await rust(await scratch(files, "guard-"), Object.keys(files), layered);
    expect(issues.map(({ file, rule }) => [file, rule])).toEqual([["apps/lathe/Cargo.toml", "rust-layers"]]);
  });
});
