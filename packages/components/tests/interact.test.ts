import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { expect, it } from "vitest";
import { Interact } from "@/ui/index";
import Brief from "@/ui/focus/Brief.svelte";
import type { Schema } from "@workshop/interact";

const schema: Schema = {
  type: "object",
  required: ["mode"],
  properties: {
    mode: {
      type: "string",
      title: "Mode",
      oneOf: [
        { const: "a", title: "Alpha", description: "first" },
        { const: "b", title: "Beta" },
      ],
      default: "a",
    },
    ok: { type: "boolean", title: "Proceed" },
    key: { type: "string", title: "Key", writeOnly: true, "x-when": { path: "$.mode", eq: "b" } },
    pin: { type: "string", title: "Pin", writeOnly: true },
    count: { type: "integer", title: "Count", minimum: 1, maximum: 3 },
  },
};

it("renders header, facts, choices and secret masks", () => {
  const { body } = render(Interact, {
    props: {
      schema,
      title: "Choose",
      facts: ["one", "two", "three", "four"],
      meta: "group / task",
      countdown: "5m",
      priority: "critical",
      onadopt: () => {},
      onescalate: () => {},
      oncancel: () => {},
    },
  });
  expect(body).toContain("Choose");
  expect(body).toContain("critical");
  expect(body).toContain("5m");
  expect(body).toContain("Alpha");
  expect(body).toContain("first");
  expect(body).toContain("Yes");
  expect(body).toContain('type="password"');
  expect(body).toContain("Secret · masked");
  expect(body).toContain("Adopt default");
  expect(body).toContain("Escalate");
  expect(body).toContain("Cancel");
  expect(body).toContain("three");
  expect(body).not.toContain("four");
  expect(body).toContain("Confirm");
});

it("hides dependent fields until their condition holds", () => {
  const hidden = render(Interact, { props: { schema, initial: { pin: "x" } } }).body;
  expect(hidden).not.toContain(">Key<");
  const shown = render(Interact, { props: { schema, initial: { mode: "b" }, submitlabel: "Go", error: "boom" } }).body;
  expect(shown).toContain("Key");
  expect(shown).toContain("Go");
  expect(shown).toContain("boom");
});

it("renders provenance top bar, entity chips, secretary review callout and semantic facts", () => {
  const uuid = "01a297f3-1234-7000-8000-abcdef012345";
  const { body } = render(Interact, {
    props: {
      schema,
      title: "Approve PLAT-8148 rollout",
      provenance: {
        group: "Workshop 自举迭代",
        groupid: "grp-1",
        path: "秘书处 / Workshop 自举迭代",
        scope: "唯一管辖 workshop 控制面与 Web 迭代",
        route: "逐级上升 · 秘书处已复核",
        reviewed: true,
        task: "P-52 交互卡信噪比增强",
      },
      note: "已核验 `pnpm guard` 绿灯，关联 material: " + uuid,
      facts: [
        "【高危】核心 PR core/engine#2397 待人工放行",
        "[AMBER] 待确认配额上限",
        "【已验绿】回归测试通过 a1b2c3d4",
      ],
      countdown: "5m · holds until human",
      priority: "high",
      onopengroup: () => {},
    },
  });
  expect(body).toContain('<button type="button" class="group');
  expect(body).toContain('title="唯一管辖 workshop 控制面与 Web 迭代"');
  expect(body).toContain("Workshop 自举迭代");
  expect(body).toContain("↗");
  expect(body).toContain("逐级上升 · 秘书处已复核");
  expect(body).toContain("P-52 交互卡信噪比增强");
  expect(body).toContain("秘书处 / Workshop 自举迭代");
  expect(body.indexOf("Workshop 自举迭代")).toBeLessThan(body.indexOf("Approve PLAT-8148 rollout"));

  expect(body).toContain('data-kind="issue"');
  expect(body).toContain('data-kind="pr"');
  expect(body).toContain('data-kind="material"');
  expect(body).toContain("PLAT-8148");
  expect(body).toContain("core/engine#2397");
  expect(body).toContain("mat · 01a297f3");
  expect(body).toContain('title="' + uuid + '"');

  expect(body).toContain('role="note"');
  expect(body).toContain("秘书处复核");
  expect(body).toMatch(/<code[^>]*>pnpm guard<\/code>/);
  expect(body.indexOf("秘书处复核")).toBeLessThan(body.indexOf("核心 PR"));

  expect(body).toContain('data-tone="danger">高危<');
  expect(body).toContain('data-tone="warn">AMBER<');
  expect(body).toContain('data-tone="ok">已验绿<');
  expect(body).toMatch(/<code[^>]*>core\/engine#2397<\/code>/);
  expect(body).toMatch(/<code[^>]*>a1b2c3d4<\/code>/);

  const staticcard = render(Interact, {
    props: {
      schema,
      title: "Direct call",
      provenance: { group: "Infra Ops", scope: "Cloud infra", route: "直通", reviewed: false },
      note: "Check `env=prod`",
    },
  }).body;
  expect(staticcard).toContain('class="group static');
  expect(staticcard).not.toContain("↗");
  expect(staticcard).toContain("直通");
  expect(staticcard).toContain("Review note");
});

it("links unambiguous internal and external entities in new tabs", () => {
  const internal = render(Brief, {
    props: {
      provenance: { group: "Group", groupid: "group/one" },
      facts: ["material: 01a297f3-1234-7000-8000-abcdef012345"],
    },
  }).body;
  expect(internal).toContain(
    'href="#/groups/group%2Fone/materials/01a297f3-1234-7000-8000-abcdef012345" target="_blank" rel="noopener noreferrer"',
  );

  const external = render(Brief, {
    props: { facts: ["Review PLAT-8148 at https://example.com/issues/PLAT-8148"] },
  }).body;
  expect(external).toContain('href="https://example.com/issues/PLAT-8148" target="_blank" rel="noopener noreferrer"');
  const briefsrc = readFileSync("src/ui/focus/Brief.svelte", "utf8");
  expect(briefsrc).toContain("a.chip {");
  expect(briefsrc).toContain("text-decoration: none;");
});

it("keeps bare entity ids as non-link chips", () => {
  const body = render(Brief, {
    props: { facts: ["material: 01a297f3-1234-7000-8000-abcdef012345"] },
  }).body;
  expect(body).toMatch(/<span class="chip[^>]*" data-kind="material"/);
  expect(body).not.toContain("href=");
});

it("promotes Continue in Leader Session as primary when discuss is true and renders material pill", () => {
  const plain = (html: string) => html.replace(/<!--.*?-->/g, "");
  const regular = render(Interact, {
    props: {
      schema,
      title: "Standard call",
      oncontinue: () => {},
    },
  }).body;
  expect(plain(regular)).toMatch(/class="secondary[^"]*"[^>]*>\s*↗ Continue in Leader Session</);
  expect(plain(regular)).toMatch(/class="primary[^"]*"[^>]*>\s*Confirm</);

  const discuss = render(Interact, {
    props: {
      schema,
      title: "Open discussion",
      discuss: true,
      material: { id: "mat-1", name: "rollout-plan.md", kind: "report", bytes: 2048 },
      oncontinue: () => {},
      onmaterial: () => {},
    },
  }).body;
  expect(plain(discuss)).toMatch(/class="primary[^"]*"[^>]*>\s*↗ Continue in Leader Session</);
  expect(plain(discuss)).toMatch(/class="secondary[^"]*"[^>]*>\s*Confirm</);
  expect(discuss).toContain('<button type="button" class="attach');
  expect(discuss).toContain("rollout-plan.md");
  expect(discuss).toContain("report · 2.0 KB");

  const minimal = render(Interact, {
    props: {
      schema,
      title: "Fallback summary",
      material: { id: "mat-min", title: "Draft memo", preview: "Key findings inside" },
      onmaterial: () => {},
    },
  }).body;
  expect(minimal).toContain("Draft memo");
  expect(minimal).toContain("Key findings inside");
  expect(minimal).not.toContain("attachmeta");

  const idonly = render(Interact, {
    props: { schema, title: "Bare summary", material: { id: "mat-only" }, onmaterial: () => {} },
  }).body;
  expect(idonly).toContain("mat-only");
});

it("clamps oversized facts blocks with a clean expand toggle", () => {
  const longfact = "Detail ".repeat(30);
  const { body } = render(Interact, {
    props: {
      schema,
      title: "Long summary",
      facts: [longfact, "second short fact"],
    },
  });
  expect(body).toContain('data-clamped="true"');
  expect(body).toContain("clamped");
  expect(body).toContain('aria-expanded="false"');
  expect(body).toContain("Show more");

  const many = render(Interact, {
    props: {
      schema,
      title: "Many facts",
      facts: ["a", "b", "c", "d", "e"],
    },
  }).body;
  expect(many).toContain("Show 2 more");
  expect(many).not.toContain(">d<");
});
