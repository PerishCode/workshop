import { expect, it } from "vitest";
import { agents } from "@/paths";

it("targets Codex and Antigravity", () => {
  expect(agents("/home")).toEqual(["/home/.codex/skills", "/home/.gemini/antigravity-cli/skills"]);
});
