import { access, readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const pub = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../public");

describe("chrome manifest icons", () => {
  it("declares valid extension and action icons that exist on disk", async () => {
    const raw = await readFile(path.join(pub, "manifest.json"), "utf8");
    const manifest = JSON.parse(raw) as {
      icons?: Record<string, string>;
      action?: { ["default_icon"]?: Record<string, string>; ["default_popup"]?: string };
    };
    expect(manifest.icons).toEqual({
      "16": "icon16.png",
      "32": "icon32.png",
      "48": "icon48.png",
      "128": "icon128.png",
    });
    expect(manifest.action?.["default_icon"]).toEqual({
      "16": "icon16.png",
      "32": "icon32.png",
      "48": "icon48.png",
    });
    const files = new Set([
      ...Object.values(manifest.icons ?? {}),
      ...Object.values(manifest.action?.["default_icon"] ?? {}),
    ]);
    for (const file of files) {
      await expect(access(path.join(pub, file))).resolves.toBeUndefined();
    }
    const popup = await readFile(path.join(pub, manifest.action?.["default_popup"] ?? "popup.html"), "utf8");
    expect(popup).toContain("<svg");
    expect(popup).toContain("#eb8a44");
  });
});
