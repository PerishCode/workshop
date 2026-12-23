import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";
import { parselocal, setopener, type Localtarget } from "@/prose/open";
import { blocks, spans, type Inline } from "@/prose/parse";
import { Composer } from "@/ui/index";
import Prose, { tapext, taplocal } from "@/ui/mark/Prose.svelte";

afterEach(() => {
  setopener(null);
});

it("parses headings, lists, quotes, rules and closed fences", () => {
  const source = [
    "# Title",
    "#### Deep",
    "",
    "- First **bold**",
    "- Second *italic* and `code`",
    "",
    "1. Ordered",
    "",
    "> Quoted line",
    "",
    "---",
    "",
    "```ts",
    "const x = 1;",
    "```",
  ].join("\n");

  const items = [
    [
      { kind: "text", text: "First " },
      { kind: "strong", text: "bold" },
    ],
    [
      { kind: "text", text: "Second " },
      { kind: "em", text: "italic" },
      { kind: "text", text: " and " },
      { kind: "code", text: "code" },
    ],
  ];

  expect(blocks(source)).toEqual([
    { kind: "heading", level: 1, spans: [{ kind: "text", text: "Title" }] },
    { kind: "heading", level: 4, spans: [{ kind: "text", text: "Deep" }] },
    { kind: "list", ordered: false, items },
    { kind: "list", ordered: true, items: [[{ kind: "text", text: "Ordered" }]] },
    { kind: "quote", spans: [{ kind: "text", text: "Quoted line" }] },
    { kind: "rule" },
    { kind: "code", lang: "ts", code: "const x = 1;" },
  ]);
});

it("keeps unclosed fences and incomplete inline markers as plain text without losing content", () => {
  expect(blocks("```ts\nconst draft = 1;")).toEqual([
    { kind: "paragraph", spans: [{ kind: "text", text: "```ts\nconst draft = 1;" }] },
  ]);
  expect(blocks("```ts")).toEqual([{ kind: "paragraph", spans: [{ kind: "text", text: "```ts" }] }]);
  for (const sample of ["Unclosed **bold", "Unclosed *em", "Unclosed `code", "Unclosed [link](https://a"]) {
    expect(spans(sample)).toEqual([{ kind: "text", text: sample }]);
  }
});

it("allows https and file links while neutralizing unsafe link protocols", () => {
  const rendered = render(Prose, {
    props: {
      text: [
        "[Docs](https://workshop.perish/docs)",
        "[Patch](file:///tmp/patch.diff)",
        "[Click](javascript:alert(1))",
        "[Data](data:text/html,<script>1</script>)",
      ].join(" "),
    },
  }).body;

  expect(rendered).toContain('href="https://workshop.perish/docs"');
  expect(rendered).toContain('target="_blank"');
  expect(rendered).toContain('rel="noopener noreferrer"');
  expect(rendered).toMatch(
    /<button[^>]*type="button"[^>]*class="ref[^"]*"[^>]*title="file:\/\/\/tmp\/patch\.diff[^"]*"[^>]*>Patch<\/button>/,
  );
  expect(rendered).toContain("Click");
  expect(rendered).toContain("Data");
  expect(rendered).not.toContain("javascript:");
  expect(rendered).not.toContain("data:text/html");
});

it("renders Composer as a plain markdown editor", () => {
  const draft = "## Update\n\n- **Ready** with [spec](https://workshop.perish)\n\n```ts\nunclosed";
  const rendered = render(Composer, { props: { label: "Message", value: draft } }).body;
  expect(rendered).toContain("<textarea");
  expect(rendered).not.toContain("Preview");
  expect(rendered).toContain("unclosed");
});

it("parses and renders GFM pipe tables with inline formatting", () => {
  const source = [
    "| Command | Result |",
    "| --- | --- |",
    "| `status` | **ok** |",
    "| `tabs` | [docs](https://workshop.perish) |",
  ].join("\n");
  const rows = [
    [[{ kind: "code", text: "status" }], [{ kind: "strong", text: "ok" }]],
    [
      [{ kind: "code", text: "tabs" }],
      [{ kind: "link", label: "docs", href: "https://workshop.perish", local: false }],
    ],
  ];
  expect(blocks(source)).toEqual([
    {
      kind: "table",
      align: ["left", "left"],
      head: [[{ kind: "text", text: "Command" }], [{ kind: "text", text: "Result" }]],
      rows,
    },
  ]);
  const html = render(Prose, { props: { text: source } }).body;
  expect(html).toContain("<table");
  expect(html).toContain("<th");
  expect(html).toContain("<td");
  expect(html).toMatch(/<strong[^>]*>.*ok.*<\/strong>/);
  expect(html).toContain('href="https://workshop.perish"');

  const prosesrc = readFileSync("src/ui/mark/Prose.svelte", "utf8");
  expect(prosesrc).toContain("background: var(--code)");
  expect(prosesrc).toContain("color: var(--onwell)");
  expect(prosesrc).toContain("background: var(--surface)");
  expect(prosesrc).toContain("background: var(--panel)");
  expect(prosesrc).toContain("grid-template-columns: minmax(0, 1fr)");
  expect(prosesrc).toContain("overflow-x: auto");
});

it("parses single-dash CJK tables, alignment, optional pipes and inline headers", () => {
  const source = [
    "| **批次** | *主题* | `核心` | [依赖](https://workshop.perish) |",
    "|-|-|-|-|",
    "| **Batch G-1** | **CLI 自动 Push** | ... | 独立 |",
  ].join("\n");

  const rows = [
    [
      [{ kind: "strong", text: "Batch G-1" }],
      [{ kind: "strong", text: "CLI 自动 Push" }],
      [{ kind: "text", text: "..." }],
      [{ kind: "text", text: "独立" }],
    ],
  ];
  const parsed = blocks(source);
  expect(parsed).toEqual([
    {
      kind: "table",
      align: ["left", "left", "left", "left"],
      head: [
        [{ kind: "strong", text: "批次" }],
        [{ kind: "em", text: "主题" }],
        [{ kind: "code", text: "核心" }],
        [{ kind: "link", label: "依赖", href: "https://workshop.perish", local: false }],
      ],
      rows,
    },
  ]);

  const aligned = ["Key | Mid | Num | Raw", ":-|:-:|-:| - ", "a | b | 1 | x"].join("\n");
  const cells = [
    [
      [{ kind: "text", text: "a" }],
      [{ kind: "text", text: "b" }],
      [{ kind: "text", text: "1" }],
      [{ kind: "text", text: "x" }],
    ],
  ];
  expect(blocks(aligned)).toEqual([
    {
      kind: "table",
      align: ["left", "center", "right", "left"],
      head: [
        [{ kind: "text", text: "Key" }],
        [{ kind: "text", text: "Mid" }],
        [{ kind: "text", text: "Num" }],
        [{ kind: "text", text: "Raw" }],
      ],
      rows: cells,
    },
  ]);

  const html = render(Prose, { props: { text: aligned } }).body;
  expect(html).toContain('data-align="left"');
  expect(html).toContain('data-align="center"');
  expect(html).toContain('data-align="right"');
});

it("handles escaped pipes, code-span pipes and uneven columns in tables", () => {
  const source = [
    "| Expr | Escaped | Note |",
    "| - | :-: | -: |",
    "| `a | b` | x \\| y | ok |",
    "| `c \\| d` |",
    "| 1 | 2 | 3 | 4 |",
  ].join("\n");

  expect(blocks(source)).toEqual([
    {
      kind: "table",
      align: ["left", "center", "right"],
      head: [[{ kind: "text", text: "Expr" }], [{ kind: "text", text: "Escaped" }], [{ kind: "text", text: "Note" }]],
      rows: [
        [[{ kind: "code", text: "a | b" }], [{ kind: "text", text: "x | y" }], [{ kind: "text", text: "ok" }]],
        [[{ kind: "code", text: "c \\| d" }], [], []],
        [[{ kind: "text", text: "1" }], [{ kind: "text", text: "2" }], [{ kind: "text", text: "3" }]],
      ],
    },
  ]);
});

it("parses adjacent tables and falls back gracefully on non-table pipe lines", () => {
  const adjacent = [
    "## Summary",
    "| Col |",
    "|-|",
    "| Val |",
    "Intro line",
    "| A | B |",
    "| - | - |",
    "| 1 | 2 |",
    "- item | with pipe",
  ].join("\n");

  expect(blocks(adjacent)).toEqual([
    { kind: "heading", level: 2, spans: [{ kind: "text", text: "Summary" }] },
    {
      kind: "table",
      align: ["left"],
      head: [[{ kind: "text", text: "Col" }]],
      rows: [[[{ kind: "text", text: "Val" }]]],
    },
    { kind: "paragraph", spans: [{ kind: "text", text: "Intro line" }] },
    {
      kind: "table",
      align: ["left", "left"],
      head: [[{ kind: "text", text: "A" }], [{ kind: "text", text: "B" }]],
      rows: [[[{ kind: "text", text: "1" }], [{ kind: "text", text: "2" }]]],
    },
    { kind: "list", ordered: false, items: [[{ kind: "text", text: "item | with pipe" }]] },
  ]);

  const fallback = ["just | pipes", "", "| A | B |", "| - | - | - |", "", "| A | B |", "| - | bad |"].join("\n");

  expect(blocks(fallback)).toEqual([
    { kind: "paragraph", spans: [{ kind: "text", text: "just | pipes" }] },
    { kind: "paragraph", spans: [{ kind: "text", text: "| A | B |\n| - | - | - |" }] },
    { kind: "paragraph", spans: [{ kind: "text", text: "| A | B |\n| - | bad |" }] },
  ]);

  const headonly = render(Prose, { props: { text: "| A | B |\n| - | - |" } }).body;
  expect(headonly).toContain("<thead");
  expect(headonly).not.toContain("<tbody");
});

it("autolinks bare http and https URLs while trimming trailing punctuation and preserving balanced parens", () => {
  expect(
    spans("See (https://en.wikipedia.org/wiki/Rust_(programming_language)). Also http://localhost:8080/health; ok."),
  ).toEqual([
    { kind: "text", text: "See (" },
    {
      kind: "link",
      label: "https://en.wikipedia.org/wiki/Rust_(programming_language)",
      href: "https://en.wikipedia.org/wiki/Rust_(programming_language)",
      local: false,
    },
    { kind: "text", text: "). Also " },
    { kind: "link", label: "http://localhost:8080/health", href: "http://localhost:8080/health", local: false },
    { kind: "text", text: "; ok." },
  ]);

  expect(spans("参考 https://example.com/a，然后（https://example.com/b）和 [https://example.com/c]: 结束。")).toEqual([
    { kind: "text", text: "参考 " },
    { kind: "link", label: "https://example.com/a", href: "https://example.com/a", local: false },
    { kind: "text", text: "，然后（" },
    { kind: "link", label: "https://example.com/b", href: "https://example.com/b", local: false },
    { kind: "text", text: "）和 [" },
    { kind: "link", label: "https://example.com/c", href: "https://example.com/c", local: false },
    { kind: "text", text: "]: 结束。" },
  ]);

  expect(spans("Keep foohttps://example.com plain.")).toEqual([
    { kind: "text", text: "Keep foohttps://example.com plain." },
  ]);

  const html = render(Prose, { props: { text: "Visit https://workshop.perish/docs." } }).body;
  expect(html).toContain('href="https://workshop.perish/docs"');
  expect(html).toContain('target="_blank"');
  expect(html).toContain('rel="noopener noreferrer"');

  const stop = vi.fn();
  tapext({ stopPropagation: stop });
  expect(stop).toHaveBeenCalledTimes(1);

  const src = readFileSync("src/ui/mark/Prose.svelte", "utf8");
  expect(src).toContain("onclick={tapext}");
  expect(src).toContain("taplocal(e, node)");
  expect(src).not.toMatch(/#[0-9a-f]{3,8}\b/i);
});

it("parses local markdown links and code paths, invokes setopener with reveal, and preserves ordinary code", async () => {
  expect(parselocal("file:///Users/perish/my%20dir/file.ts#L10-L20")).toEqual({
    path: "/Users/perish/my dir/file.ts",
    line: 10,
  });
  expect(parselocal("file://localhost/tmp/a.rs:42:3")).toEqual({ path: "/tmp/a.rs", line: 42, col: 3 });
  expect(parselocal("/Users/foo/bar.ts:42")).toEqual({ path: "/Users/foo/bar.ts", line: 42 });
  expect(parselocal("~/Projects/foo/bar.rs#L5")).toEqual({ path: "~/Projects/foo/bar.rs", line: 5 });
  expect(parselocal("src/foo/bar.ts:12")).toEqual({ path: "src/foo/bar.ts", line: 12 });
  expect(parselocal("packages/components/src/ui/mark/Prose.svelte#L12-L25")).toEqual({
    path: "packages/components/src/ui/mark/Prose.svelte",
    line: 12,
  });

  for (const plain of ["foo.bar()", "v1.2.3", "http://example.com/a.ts", "--flag", "guard", "/api/local/open"]) {
    expect(parselocal(plain), plain).toBeNull();
  }

  const parsed = spans(
    [
      "[A](file:///Users/foo/a.ts#L10-L20)",
      "[B](/Users/foo/bar.ts:42)",
      "[C](~/Projects/foo/bar.rs#L5)",
      "`src/foo/bar.ts:12`",
      "`foo.bar()`",
      "`v1.2.3`",
    ].join(" "),
  );
  const links = parsed.filter((node): node is Extract<Inline, { kind: "link" }> => node.kind === "link");
  const codes = parsed.filter((node): node is Extract<Inline, { kind: "code" }> => node.kind === "code");
  expect(links.map((node) => node.target)).toEqual([
    { path: "/Users/foo/a.ts", line: 10 },
    { path: "/Users/foo/bar.ts", line: 42 },
    { path: "~/Projects/foo/bar.rs", line: 5 },
    { path: "src/foo/bar.ts", line: 12 },
  ]);
  expect(codes.map((node) => node.text)).toEqual(["foo.bar()", "v1.2.3"]);

  const rendered = render(Prose, {
    props: { text: "Open `src/foo/bar.ts:12` and keep `foo.bar()` and `v1.2.3`." },
  }).body;
  expect(rendered).toMatch(/<button[^>]*type="button"[^>]*class="ref[^"]*"[^>]*>src\/foo\/bar\.ts:12<\/button>/);
  expect(rendered).toMatch(/<code[^>]*>foo\.bar\(\)<\/code>/);
  expect(rendered).toMatch(/<code[^>]*>v1\.2\.3<\/code>/);

  const opened: Localtarget[] = [];
  setopener((target) => {
    opened.push(target);
  });
  const stop = vi.fn();
  const node = links[3];
  taplocal({ stopPropagation: stop, altKey: false, shiftKey: false }, node);
  taplocal({ stopPropagation: stop, altKey: true, shiftKey: false }, node);
  taplocal(
    { stopPropagation: stop, altKey: false, shiftKey: true },
    { ...links[1], target: { path: "/Users/foo/bar.ts", line: 42, col: 3 } },
  );
  await Promise.resolve();

  expect(stop).toHaveBeenCalledTimes(3);
  expect(opened).toEqual([
    { path: "src/foo/bar.ts", line: 12 },
    { path: "src/foo/bar.ts", line: 12, reveal: true },
    { path: "/Users/foo/bar.ts", line: 42, col: 3, reveal: true },
  ]);
});

it("parses nested inline spans with bounded recovery", () => {
  const parsed = spans(
    "**Update [item #1](https://example.com/pulls/1) with `alpha-lane` opt-in `worker-channels` + keyring**",
  );
  expect(parsed).toHaveLength(1);
  expect(parsed[0]).toMatchObject({ kind: "strong" });
  if (parsed[0].kind !== "strong") return;
  expect(parsed[0].children).toEqual([
    { kind: "text", text: "Update " },
    { kind: "link", label: "item #1", href: "https://example.com/pulls/1", local: false },
    { kind: "text", text: " with " },
    { kind: "code", text: "alpha-lane" },
    { kind: "text", text: " opt-in " },
    { kind: "code", text: "worker-channels" },
    { kind: "text", text: " + keyring" },
  ]);
  expect(parsed[0].children?.map((node) => (node.kind === "link" ? node.label : node.text)).join("")).toBe(
    "Update item #1 with alpha-lane opt-in worker-channels + keyring",
  );

  expect(spans("**`code`**")[0]).toMatchObject({
    kind: "strong",
    children: [{ kind: "code", text: "code" }],
  });
  expect(spans("**prefix `a` mid `b` suffix**")[0]).toMatchObject({
    kind: "strong",
    children: [
      { kind: "text", text: "prefix " },
      { kind: "code", text: "a" },
      { kind: "text", text: " mid " },
      { kind: "code", text: "b" },
      { kind: "text", text: " suffix" },
    ],
  });
  expect(spans("[**bold** and `code`](https://example.com)")[0]).toMatchObject({
    kind: "link",
    children: [
      { kind: "strong", text: "bold" },
      { kind: "text", text: " and " },
      { kind: "code", text: "code" },
    ],
  });
  expect(spans("[`code`](https://example.com)")[0]).toMatchObject({
    kind: "link",
    children: [{ kind: "code", text: "code" }],
  });
  expect(spans("`**literal**`")).toEqual([{ kind: "code", text: "**literal**" }]);
  for (const sample of ["Unclosed **bold", "Unclosed [label", "Unclosed `code"]) {
    expect(spans(sample)).toEqual([{ kind: "text", text: sample }]);
  }

  for (const sample of ["[" + "a".repeat(20_000), "**" + "a".repeat(20_000), "`" + "a".repeat(20_000)]) {
    const start = performance.now();
    spans(sample);
    expect(performance.now() - start).toBeLessThan(20);
  }
  expect(spans("*a **b** c*")[0]).toMatchObject({
    kind: "em",
    children: [
      { kind: "text", text: "a " },
      { kind: "strong", text: "b" },
      { kind: "text", text: " c" },
    ],
  });
});

it("parses long unclosed links linearly under 20ms while keeping balanced parens", () => {
  const filelink =
    "[patch](file:///Users/dev/workspace/packages/components/src/ui/layer/very/deep/unclosed/file/path.ts#L10-L20";
  const httplink =
    "[docs](https://example.com/documentation/reference/streaming/markdown/parser/unclosed/path/segment/index";
  const fenced = "```md\n" + filelink + "\n" + httplink;
  for (const sample of [filelink, httplink]) {
    const start = performance.now();
    const out = spans(sample);
    expect(performance.now() - start).toBeLessThan(20);
    expect(out.some((node) => node.kind === "link" && node.label === "patch")).toBe(false);
    expect(out.some((node) => node.kind === "link" && node.label === "docs")).toBe(false);
    expect(out.map((node) => (node.kind === "link" ? node.label : node.text)).join("")).toBe(sample);
  }
  const fencestart = performance.now();
  const parsed = blocks(fenced);
  expect(performance.now() - fencestart).toBeLessThan(20);
  expect(parsed).toHaveLength(1);
  expect(parsed[0].kind).toBe("paragraph");
  expect(spans("See [Foo](https://en.wikipedia.org/wiki/Foo_(bar)).")).toEqual([
    { kind: "text", text: "See " },
    {
      kind: "link",
      label: "Foo",
      href: "https://en.wikipedia.org/wiki/Foo_(bar)",
      local: false,
    },
    { kind: "text", text: "." },
  ]);
});
