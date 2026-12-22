import { scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { type Issue, render } from "@/index";
import { format } from "@/packages/format";

const issues: Issue[] = [
  { file: "a.ts", rule: "identifier", message: '"repoRoot" must be a single word' },
  { file: "b.ts", rule: "comment", message: "comments are not allowed: // x" },
  { file: "c.ts", rule: "identifier", message: '"stateDir" must be a single word' },
];

describe("render", () => {
  it("lists issues, then hints once per rule in order of appearance", () => {
    const hints = { identifier: ["use object nesting", "split responsibilities"], comment: ["rename instead"] };
    expect(render(issues, hints)).toEqual([
      'a.ts: [identifier] "repoRoot" must be a single word',
      "b.ts: [comment] comments are not allowed: // x",
      'c.ts: [identifier] "stateDir" must be a single word',
      "",
      "hints:",
      "  [identifier] × 2",
      "    - use object nesting",
      "    - split responsibilities",
      "  [comment] × 1",
      "    - rename instead",
      "",
      "guard: 3 issue(s)",
    ]);
  });

  it("omits the hints block when no hints are available", () => {
    expect(render(issues.slice(1, 2))).toEqual([
      "b.ts: [comment] comments are not allowed: // x",
      "",
      "guard: 1 issue(s)",
    ]);
  });
});

const biome = JSON.stringify(
  {
    formatter: { indentStyle: "space", indentWidth: 2, lineWidth: 120 },
    html: { experimentalFullSupportEnabled: true, formatter: { enabled: true } },
  },
  null,
  2,
);

const rustfmt = 'edition = "2024"\nmax_width = 100\ntab_spaces = 4\n';

describe("format", () => {
  it("reports unformatted Rust, TypeScript, and Svelte files", async () => {
    const files: Record<string, string> = {
      "biome.json": `${biome}\n`,
      "rustfmt.toml": rustfmt,
      "apps/cli/src/main.rs": "fn main(){let x=1;}\n",
      "tools/demo/src/index.ts": "export const x=1\n",
      "apps/web/src/App.svelte": '<script lang="ts">let x=1</script>\n<p>{x}</p>\n',
    };
    const root = await scratch(files, "guard-");
    const found = await format(root, Object.keys(files));
    expect(found.map(({ file, rule }) => [file, rule]).sort()).toEqual([
      ["apps/cli/src/main.rs", "format"],
      ["apps/web/src/App.svelte", "format"],
      ["tools/demo/src/index.ts", "format"],
    ]);
  });

  it("passes when Rust, TypeScript, and Svelte files are formatted", async () => {
    const files: Record<string, string> = {
      "biome.json": `${biome}\n`,
      "rustfmt.toml": rustfmt,
      "apps/cli/src/main.rs": "fn main() {\n    let x = 1;\n    let _ = x;\n}\n",
      "tools/demo/src/index.ts": "export const x = 1;\n",
      "apps/web/src/App.svelte": '<script lang="ts">\nlet x = 1;\n</script>\n\n<p>{x}</p>\n',
    };
    const root = await scratch(files, "guard-");
    expect(await format(root, Object.keys(files))).toEqual([]);
  });
});
