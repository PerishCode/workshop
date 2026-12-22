import { data, scratch } from "@workshop/metatool";
import { expect, it } from "vitest";
import { schema } from "@/config";
import { dependencies } from "@/dependencies";
import { packages } from "@/packages/index";
import { presentation } from "@/packages/web";

const config = await data(import.meta.url, "defaults.json", schema);
const check = async (text: string, file = "apps/web/src/App.svelte") =>
  (await presentation(await scratch({ [file]: text }, "guard-"), [file])).map((issue) => issue.rule);

it("accepts scripts, svelte elements and components", async () => {
  expect(await check('<script>const value = "<div>";</script><svelte:head /><Shell {value} />')).toEqual([]);
});

it.each(["<style></style>", "<Shell onclick={() => run()} style={color} />", '<Shell style = "color:red" />'])(
  "reports web-style for %s",
  async (text) => {
    expect(await check(text)).toEqual(["web-style"]);
  },
);

it.each(["div", "h6", "svg", "article", "textarea"])("reports web-html for %s", async (tag) => {
  expect(await check("<" + tag + " />")).toEqual(["web-html"]);
});

it("checks bone-isolation in nested sources", async () => {
  expect(await check("var(--ink)", "packages/components/src/bone/text/color.ts")).toEqual(["bone-isolation"]);
  expect(await check("var(--ink)", "packages/components/src/ui/text/color.ts")).toEqual([]);
});

it("forbids hardcoded hex colors and html root font-size mutations in ui", async () => {
  expect(await check("<style>.a { color: #fff; }</style>", "packages/components/src/ui/mark/Tag.svelte")).toEqual([
    "ui-tokens",
  ]);
  expect(await check(".a { background: #09070599; }", "packages/components/src/ui/base.css")).toEqual(["ui-tokens"]);
  expect(await check("html { font-size: 80%; }", "packages/components/src/ui/base.css")).toEqual(["ui-root"]);
  expect(await check(".a { color: var(--ink); }", "packages/components/src/ui/base.css")).toEqual([]);
  expect(await check("<style>.a { color: #fff; }</style>", "packages/chart/src/Chart.svelte")).toEqual(["ui-tokens"]);
  expect(await check("<style>html { font-size: 80%; }</style>", "packages/chart/src/Chart.svelte")).toEqual([
    "ui-root",
  ]);
  expect(await check("<style>.a { color: var(--ink); }</style>", "packages/chart/src/Chart.svelte")).toEqual([]);
  expect(await check(":root { --ink: #ffffff; }", "packages/components/src/token/tokens.scss")).toEqual([]);
});

it("verifies ui/index.ts ROOMS completeness", async () => {
  const index = [
    'export { default as Tag } from "./mark/Tag.svelte";',
    'const rooms = { Tag: "mark" } as const;',
    "export { rooms as ROOMS };",
  ].join("\n");
  const ok = await scratch(
    {
      "packages/components/src/ui/index.ts": index,
      "packages/components/src/ui/mark/Tag.svelte": "<span />",
    },
    "guard-",
  );
  expect(
    await presentation(ok, ["packages/components/src/ui/index.ts", "packages/components/src/ui/mark/Tag.svelte"]),
  ).toEqual([]);

  const missing = await scratch(
    {
      "packages/components/src/ui/index.ts": index,
      "packages/components/src/ui/mark/Tag.svelte": "<span />",
      "packages/components/src/ui/focus/Button.svelte": "<button />",
    },
    "guard-",
  );
  expect(
    (
      await presentation(missing, [
        "packages/components/src/ui/index.ts",
        "packages/components/src/ui/mark/Tag.svelte",
        "packages/components/src/ui/focus/Button.svelte",
      ])
    ).map((issue) => issue.rule),
  ).toEqual(["ui-rooms", "ui-rooms"]);
});

it("checks web-layers across dependency fields", async () => {
  const manifest = (dep: string, dev?: string) =>
    JSON.stringify({
      dependencies: { ["@workshop/" + dep]: "workspace:*" },
      ...(dev ? { devDependencies: { ["@workshop/" + dev]: "workspace:*" } } : {}),
    });
  const root = await scratch(
    {
      "apps/web/package.json": manifest("bone"),
      "packages/components/package.json": manifest("client", "chart"),
      "packages/client/package.json": manifest("components", "chart"),
      "packages/chart/package.json": manifest("components", "client"),
      "embeds/chrome/package.json": manifest("components"),
    },
    "guard-",
  );
  expect((await dependencies(root, config)).map((issue) => issue.rule)).toEqual(Array(8).fill("web-layers"));
  const webmanifest = JSON.stringify({
    dependencies: {
      "@workshop/components": "workspace:*",
      "@workshop/client": "workspace:*",
      "@workshop/chart": "workspace:*",
    },
  });
  const allowed = await scratch(
    {
      "apps/web/package.json": webmanifest,
      "embeds/chrome/package.json": manifest("client"),
    },
    "guard-",
  );
  expect(await dependencies(allowed, config)).toEqual([]);
});

it("uses capitalized component names and lowercase stylesheet names", async () => {
  const root = await scratch(
    {
      "apps/web/src/App.svelte": "",
      "apps/web/src/page.svelte": "",
      "packages/components/src/ui/MyShell.svelte": "",
      "packages/components/src/token/base.scss": "",
      "packages/components/src/token/Base.css": "",
    },
    "guard-",
  );
  expect((await packages(root, config)).map((issue) => issue.file).sort()).toEqual([
    "apps/web/src/page.svelte",
    "packages/components/src/token/Base.css",
    "packages/components/src/ui/MyShell.svelte",
  ]);
});
