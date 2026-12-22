import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { z } from "zod";
import { comments } from "@/comments";
import { parse, raw } from "@/config";
import { packages } from "@/packages/index";

const defaults = await data(import.meta.url, "defaults.json", raw);
const demo = await data(import.meta.url, "demo.json", z.record(z.string(), z.string()));
const config = parse(JSON.stringify(defaults)).config!;
const repo = (files: Record<string, string>) => scratch({ "guard.json": JSON.stringify(defaults), ...files }, "guard-");
const pkg = () => Object.fromEntries(Object.entries(demo).map(([rel, content]) => [`tools/demo/${rel}`, content]));

describe("comments in text files", () => {
  it("rejects markdown, yaml, gitignore, and hook comments but keeps shebangs", async () => {
    const files = {
      "a.md": "# Title\n<!-- note -->\n",
      "b.md": "# Title only\n",
      "c.yaml": "key: value\n# note\n",
      ".gitignore": "# note\ndist/\n",
      ".githooks/pre-commit": "#!/bin/sh\nexec pnpm guard\n",
      "d.html": "<!doctype html><!-- note --><p>ok</p>\n",
    };
    const root = await repo(files);
    const issues = await comments(root, Object.keys(files));
    expect(issues.map((issue) => issue.file)).toEqual(["a.md", "c.yaml", ".gitignore", "d.html"]);
  });
  it("rejects svelte template, style, and script comments while keeping strings and regexes", async () => {
    const files = {
      "a.svelte": "<script>const url = 'https://example.com'; const re = /a\\/\\//;</script><p>ok</p>\n",
      "b.svelte": "<!-- hidden --><p>ok</p>\n",
      "c.svelte": "<style>/* css */ p { color: var(--ink); }</style><p>ok</p>\n",
      "d.svelte": "<script>// js\nconst x = 1;</script><p>{x}</p>\n",
      "e.svelte": "<script>const x = /* block */ 1;</script><p>{x}</p>\n",
      "f.svelte": "<script>const x = `${/* tpl */ 1}`;</script><p>{x}</p>\n",
      "g.css": "/* css */\n.box { color: red; }\n",
    };
    const root = await repo(files);
    const issues = await comments(root, Object.keys(files));
    expect(issues.map((issue) => issue.file)).toEqual([
      "b.svelte",
      "c.svelte",
      "d.svelte",
      "e.svelte",
      "f.svelte",
      "g.css",
    ]);
  });
});

describe("comments in code", () => {
  it("rejects line, block, and doc comments anywhere in a package", async () => {
    const text = "/** doc */\nexport const value = 1; // trailing\n/* block */\n";
    const root = await repo({ ...pkg(), "tools/demo/src/index.ts": text });
    const issues = (await packages(root, config)).filter((issue) => issue.rule === "comment");
    expect(issues).toHaveLength(3);
  });

  it("keeps shebangs and comment-like text in strings and regexes", async () => {
    const text = '#!/usr/bin/env node\nexport const url = "https://example.com";\nexport const slashes = /a\\/\\//;\n';
    const root = await repo({ ...pkg(), "tools/demo/bin/demo.mjs": text });
    expect(await packages(root, config)).toEqual([]);
  });
});
