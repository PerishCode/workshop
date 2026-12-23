import { data, scratch } from "@workshop/metatool";
import { describe, expect, it } from "vitest";
import { parse, raw } from "@/config";
import { swift } from "@/packages/swift";
const defaults = await data(import.meta.url, "defaults.json", raw);
const config = parse(JSON.stringify(defaults)).config!;
const run = async (files: Record<string, string>) =>
  swift(await scratch({ "guard.json": JSON.stringify(defaults), ...files }, "swift-"), Object.keys(files), config);
const source = (name: string, text = "struct Model {}") => ({ [`clients/macos/Sources/WorkshopCore/${name}`]: text });
describe("swift", () => {
  it("checks names and comments", async () => {
    expect((await run(source("group_view.swift", "struct GroupView {}"))).map((x) => x.rule)).toContain("swift-shape");
    expect(
      (await run(source("GroupView.swift", 'let url = "https://workshop.perish/api/v1"'))).map((x) => x.rule),
    ).not.toContain("swift-comments");
    expect((await run(source("GroupView.swift", "// x"))).map((x) => x.rule)).toContain("swift-comments");
  });
  it("checks colors", async () => {
    expect(
      (await run(source("SomeView.swift", "let x = Color(red: 1, green: 0, blue: 0)"))).map((x) => x.rule),
    ).toContain("swift-color");
    expect((await run(source("SomeView.swift", 'let x = "#ff00aa"'))).map((x) => x.rule)).toContain("swift-color");
    expect((await run(source("Theme.swift", "let x = Color(red: 1)"))).map((x) => x.rule)).not.toContain("swift-color");
  });
  it("checks view and code limits", async () => {
    expect(
      (await run(source("LongView.swift", "struct LongView: View {}\n".repeat(281)))).map((x) => x.rule),
    ).toContain("swift-shape");
    expect((await run(source("Model.swift", "struct Model {}\n".repeat(300)))).map((x) => x.rule)).not.toContain(
      "swift-shape",
    );
    expect((await run(source("Model.swift", "struct Model {}\n".repeat(401)))).map((x) => x.rule)).toContain(
      "swift-shape",
    );
  });
  it("checks format", async () => {
    const found = await run({ ".swift-format": "{}", ...source("GroupView.swift", "struct GroupView {}") });
    expect(found).toBeDefined();
  });
});
