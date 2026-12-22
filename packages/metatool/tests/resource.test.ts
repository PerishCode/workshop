import path from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { z } from "zod";
import { data, resource, root } from "@/resource";
import { scratch } from "@/scratch";

describe("resource", () => {
  it("finds the package root from a caller url", async () => {
    expect(path.basename(await root(import.meta.url))).toBe("metatool");
  });

  it("reads text and json from the package resources directory", async () => {
    expect(await resource(import.meta.url, "sample.txt")).toBe("sample\n");
    expect(await data(import.meta.url, "sample.json", z.object({ name: z.string() }))).toEqual({ name: "sample" });
  });

  it("resolves the same resources from a nested source path", async () => {
    const dir = await scratch({ "package.json": "{}", "resources/a.txt": "a", "dist/deep/entry.js": "" });
    const url = pathToFileURL(path.join(dir, "dist", "deep", "entry.js")).href;
    expect(await resource(url, "a.txt")).toBe("a");
  });

  it("rejects data that does not match the schema", async () => {
    await expect(data(import.meta.url, "sample.json", z.object({ name: z.number() }))).rejects.toThrow();
  });

  it("rejects missing resources", async () => {
    await expect(resource(import.meta.url, "missing.txt")).rejects.toThrow();
  });
});
