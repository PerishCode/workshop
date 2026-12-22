import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { Bay, Skin } from "@/bone/index";

it("composes independent hooks", () => {
  expect({ ...Bay("grid"), ...Skin("panel") }).toEqual({
    "data-bay": "grid",
    "data-skin": "panel",
  });
});

it("keeps structure independent of tokens", () => {
  for (const file of readdirSync("src/bone", { recursive: true, withFileTypes: true })) {
    if (file.isFile()) expect(readFileSync(file.parentPath + "/" + file.name, "utf8")).not.toContain("var(--");
  }
});
