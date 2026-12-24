import { expect, it } from "vitest";
import { quotaweight } from "@/dashboard/quota";

it("aligns P-119B fallback quota weights", () => {
  expect(quotaweight({ key: "pi-check" })).toBe(1);
  expect(quotaweight({ harness: "pi", model: "lathe-gemini-light" })).toBe(3);
  expect(quotaweight({ harness: "pi", model: "lathe-gemini-standard" })).toBe(8);
  expect(quotaweight({ key: "codex-sol-standard" })).toBe(8);
  expect(quotaweight({ model: "gpt-6.2-sol", tier: "standard" })).toBe(8);
  expect(quotaweight({ key: "codex-light" })).toBe(3);
  expect(quotaweight({ key: "codex-standard" })).toBe(25);
});
