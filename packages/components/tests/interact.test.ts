import { render } from "svelte/server";
import { expect, it } from "vitest";
import { Interact } from "@/ui/index";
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
