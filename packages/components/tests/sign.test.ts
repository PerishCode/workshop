import { signs } from "@workshop/icon";
import { expect, it } from "vitest";
it("exports legacy signs and structured nodes", () => {
  expect(signs.folder[0].type).toBe("path");
  expect(signs.codex[0].type).toBe("path");
  expect(signs.copy[0].type).toBe("rect");
  expect(signs.feedback[0].type).toBe("path");
});
