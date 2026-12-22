import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { parse, raw } from "@/config";
import { dependencies } from "@/dependencies";

const defaults = await data(import.meta.url, "defaults.json", raw);
const config = parse(JSON.stringify(defaults)).config!;
const repo = (files: Record<string, string>) => scratch({ "guard.json": JSON.stringify(defaults), ...files }, "guard-");

const manifest = (fields: Record<string, Record<string, string>>) => JSON.stringify(fields);

describe("dependencies", () => {
  it("accepts workspace:* and exact versions in root and tools packages", async () => {
    const root = await repo({
      "package.json": manifest({ devDependencies: { a: "1.2.3" } }),
      "tools/demo/package.json": manifest({
        dependencies: { "@workshop/guard": "workspace:*", typescript: "7.0.2" },
        devDependencies: { "@types/node": "24.19.2" },
      }),
    });
    expect(await dependencies(root, config)).toEqual([]);
  });

  it.each(["^1.2.3", "~1.2.3", "1.2", "latest", "*", "workspace:^", "1.2.3-beta.1", ">=1.0.0"])(
    "rejects %s",
    async (version) => {
      const root = await repo({ "tools/demo/package.json": manifest({ dependencies: { x: version } }) });
      const issues = await dependencies(root, config);
      expect(issues.map((issue) => [issue.file, issue.rule])).toEqual([
        ["tools/demo/package.json", "dependency-version"],
      ]);
    },
  );

  it("checks every dependency field", async () => {
    const root = await repo({
      "package.json": manifest({
        dependencies: { a: "^1.0.0" },
        devDependencies: { b: "^1.0.0" },
        optionalDependencies: { c: "^1.0.0" },
        peerDependencies: { d: "^1.0.0" },
      }),
    });
    expect(await dependencies(root, config)).toHaveLength(4);
  });
});
