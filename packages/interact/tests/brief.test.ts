import { expect, it } from "vitest";
import { extractentities, parsefact, tokenize } from "@/index";

it("extracts deduplicated issue, PR and material entities in order with a visual cap", () => {
  const uuid = "01a297f3-1234-7000-8000-abcdef012345";
  const found = extractentities(
    "Approve PLAT-8148 and P-51 for core/engine#2397",
    [
      "【高危】重复提及 PLAT-8148 与 infra/apps#2178",
      "material: " + uuid + " 已归档",
      "Also check INFRA-333 and commit: a1b2c3d4e5",
    ],
    "秘书处复核：参照 " + uuid + " 与 PLAT-9999",
  );
  expect(found).toEqual([
    { kind: "issue", label: "PLAT-8148", value: "PLAT-8148" },
    { kind: "issue", label: "P-51", value: "P-51" },
    { kind: "pr", label: "core/engine#2397", value: "core/engine#2397" },
    { kind: "pr", label: "infra/apps#2178", value: "infra/apps#2178" },
    { kind: "material", label: "mat · 01a297f3", value: uuid },
    { kind: "issue", label: "INFRA-333", value: "INFRA-333" },
  ]);
  expect(found).toHaveLength(6);
});

it("extracts short material ids, commit shas, and ignores encoding tokens", () => {
  const found = extractentities("Check UTF-8 and SHA-256", ["material 01a297f3", "commit: deadbeef12"]);
  expect(found).toEqual([
    { kind: "material", label: "mat · 01a297f3", value: "01a297f3" },
    { kind: "material", label: "sha · deadbeef", value: "deadbeef12" },
  ]);
});

it("parses bracketed, colon and key=value fact prefixes into semantic tones", () => {
  expect(parsefact("【高危】阻塞 PLAT-8148 发布")).toMatchObject({
    tag: "高危",
    tone: "danger",
    spans: [
      { kind: "text", text: "阻塞 " },
      { kind: "code", text: "PLAT-8148" },
      { kind: "text", text: " 发布" },
    ],
  });
  expect(parsefact("【阻塞】等待合并 core/engine#2397")).toMatchObject({ tag: "阻塞", tone: "danger" });
  expect(parsefact("[RED] CI failure on main")).toMatchObject({ tag: "RED", tone: "danger" });
  expect(parsefact("[AMBER] 配额偏低")).toMatchObject({ tag: "AMBER", tone: "warn" });
  expect(parsefact("【待确认】是否降级")).toMatchObject({ tag: "待确认", tone: "warn" });
  expect(parsefact("[GREEN] 回归已通过")).toMatchObject({ tag: "GREEN", tone: "ok" });
  expect(parsefact("【已验绿】全部单测通过")).toMatchObject({ tag: "已验绿", tone: "ok" });
  expect(parsefact("背景：需要人工放行")).toMatchObject({
    tag: "背景",
    tone: "info",
    spans: [{ kind: "text", text: "需要人工放行" }],
  });
  expect(parsefact("Scope: affects worker pool")).toMatchObject({
    tag: "Scope",
    tone: "info",
    spans: [{ kind: "text", text: "affects worker pool" }],
  });
  expect(parsefact("status=blocked waiting on approval")).toMatchObject({
    tag: "status=blocked",
    tone: "danger",
    spans: [{ kind: "text", text: "waiting on approval" }],
  });
  expect(parsefact("[Credits] remaining 64%")).toMatchObject({ tag: "Credits", tone: "info" });
});

it("does not misparse URLs or long sentences as colon labels", () => {
  const url = parsefact("https://forgejo.example.com/core/engine#2397 needs review");
  expect(url.tag).toBeUndefined();
  expect(url.tone).toBe("info");
  expect(url.spans).toEqual([
    { kind: "text", text: "https://forgejo.example.com/" },
    { kind: "code", text: "core/engine#2397" },
    { kind: "text", text: " needs review" },
  ]);

  const long = parsefact("This sentence has more than twenty four characters before colon: keep intact");
  expect(long.tag).toBeUndefined();
  expect(long.tone).toBe("info");
});

it("tokenizes backticks, tickets, PRs, key=val pairs and short hex shas without touching plain words", () => {
  expect(tokenize("Run `pnpm guard` for PLAT-8148 on core/engine#2397 at a1b2c3d4 with env=prod")).toEqual([
    { kind: "text", text: "Run " },
    { kind: "code", text: "pnpm guard" },
    { kind: "text", text: " for " },
    { kind: "code", text: "PLAT-8148" },
    { kind: "text", text: " on " },
    { kind: "code", text: "core/engine#2397" },
    { kind: "text", text: " at " },
    { kind: "code", text: "a1b2c3d4" },
    { kind: "text", text: " with " },
    { kind: "code", text: "env=prod" },
  ]);
  expect(tokenize("decided facade 20261221 https://x.io?a=1")).toEqual([
    { kind: "text", text: "decided facade 20261221 https://x.io?a=1" },
  ]);
  expect(tokenize("")).toEqual([]);
});
