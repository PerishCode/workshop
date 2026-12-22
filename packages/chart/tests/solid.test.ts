import { describe, expect, it } from "vitest";
import { solid } from "@/solid";

describe("solid", () => {
  it("keeps opaque colors untouched", () => {
    expect(solid("rgb(215, 202, 181)", "rgb(0, 0, 0)")).toBe("rgb(215, 202, 181)");
  });

  it("flattens color-mix hairlines over the backdrop", () => {
    expect(solid("color-mix(in srgb, rgb(244, 234, 217) 10%, transparent)", "rgb(30, 26, 22)")).toBe("rgb(51, 47, 42)");
    expect(solid("color-mix(in srgb, rgb(0, 0, 0) 50%, rgb(255, 255, 255))", "rgb(0, 0, 0)")).toBe(
      "rgb(128, 128, 128)",
    );
  });

  it("flattens computed srgb colors and eight digit hex", () => {
    expect(solid("color(srgb 1 1 1 / 0.5)", "rgb(0, 0, 0)")).toBe("rgb(128, 128, 128)");
    expect(solid("#ffffff80", "rgb(0, 0, 0)")).toBe("rgb(128, 128, 128)");
  });

  it("returns unknown values as they are", () => {
    expect(solid("var(--missing)", "rgb(0, 0, 0)")).toBe("var(--missing)");
  });
});
