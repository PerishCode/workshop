import { readFile } from "node:fs/promises";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { scratch } from "@/scratch";

describe("scratch", () => {
  it("creates a temporary directory with nested files", async () => {
    const dir = await scratch({ "a.txt": "a", "b/c/d.txt": "d" }, "metatool-");
    expect(path.basename(dir).startsWith("metatool-")).toBe(true);
    expect(await readFile(path.join(dir, "b", "c", "d.txt"), "utf8")).toBe("d");
  });
});
