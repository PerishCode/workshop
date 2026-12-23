import { data, scratch } from "@workshop/metatool";
import { afterEach, describe, expect, it } from "vitest";
import { parse, raw } from "@/config";
import { swift } from "@/packages/swift";
const defaults = await data(import.meta.url, "defaults.json", raw);
const config = parse(JSON.stringify(defaults)).config!;
const run = async (files: Record<string, string>, strict = false) =>
  swift(
    await scratch({ "guard.json": JSON.stringify(defaults), ...files }, "swift-"),
    Object.keys(files),
    config,
    strict,
  );
const source = (name: string, text = "struct Model {}") => ({ [`clients/macos/Sources/WorkshopCore/${name}`]: text });
const base = (): Record<string, string> => ({
  "clients/macos/Package.swift": "import PackageDescription\n",
  "clients/macos/.swift-format": "{}\n",
  "clients/macos/Sources/WorkshopKit/Model.swift": "import Foundation\nstruct Model {}\n",
  "clients/macos/Sources/WorkshopUI/Components/Card.swift": "import SwiftUI\nstruct Card {}\n",
  "clients/macos/Sources/WorkshopUI/AppKitBridge/Bridge.swift":
    "import AppKit\nimport SwiftUI\nstruct Bridge: NSViewRepresentable {}\n",
  "clients/macos/Sources/WorkshopFeatures/Board/Screen.swift":
    "import SwiftUI\nimport WorkshopKit\nimport WorkshopUI\nstruct Screen {}\n",
  "clients/macos/Sources/WorkshopApp/Main.swift": "import AppKit\nimport SwiftUI\nstruct Main {}\n",
  "clients/macos/Tests/WorkshopKitTests/ModelTests.swift": "import XCTest\nfinal class ModelTests: XCTestCase {}\n",
});
const fill = (count: number, prefix = "struct Item {}\n") => prefix.repeat(count);

afterEach(() => {
  delete process.env.GUARD_MACOS_V2;
});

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
  it("accepts a valid v2 four layer fixture", async () => {
    expect(await run(base())).toEqual([]);
  });
  it("rejects forbidden root entries and targets", async () => {
    const root = {
      ...base(),
      "clients/macos/Workshop.xcodeproj/project.pbxproj": "",
      "clients/macos/build.sh": "echo hi\n",
    };
    const issues = await run(root);
    expect(issues.some((x) => x.file === "clients/macos/Workshop.xcodeproj" && x.rule === "swift-shape")).toBe(true);
    expect(issues.some((x) => x.file === "clients/macos/build.sh" && x.rule === "swift-shape")).toBe(true);
    const target = {
      ...base(),
      "clients/macos/Sources/WorkshopCore/Legacy.swift": "struct Legacy {}\n",
      "clients/macos/Sources/WorkshopExtra/Extra.swift": "struct Extra {}\n",
    };
    const found = await run(target);
    expect(found.some((x) => x.file === "clients/macos/Sources/WorkshopCore" && x.rule === "swift-shape")).toBe(true);
    expect(found.some((x) => x.file === "clients/macos/Sources/WorkshopExtra" && x.rule === "swift-shape")).toBe(true);
  });
  it("rejects directories with more than ten children", async () => {
    const files = base();
    for (let index = 0; index < 11; index++)
      files[`clients/macos/Sources/WorkshopKit/Item${index}.swift`] = `struct Item${index} {}\n`;
    const found = await run(files);
    expect(found.some((x) => x.file === "clients/macos/Sources/WorkshopKit" && x.rule === "swift-shape")).toBe(true);
  });
  it("enforces target line limits", async () => {
    const checks: Array<[string, number]> = [
      ["clients/macos/Sources/WorkshopApp/Big.swift", 200],
      ["clients/macos/Sources/WorkshopUI/Big.swift", 300],
      ["clients/macos/Sources/WorkshopFeatures/Big.swift", 300],
      ["clients/macos/Sources/WorkshopKit/Big.swift", 400],
      ["clients/macos/Tests/WorkshopKitTests/Big.swift", 400],
    ];
    for (const [file, max] of checks) {
      expect((await run({ ...base(), [file]: fill(max) })).some((x) => x.file === file)).toBe(false);
      expect(
        (await run({ ...base(), [file]: fill(max + 1) })).some((x) => x.file === file && x.rule === "swift-shape"),
      ).toBe(true);
    }
  });
  it("enforces unidirectional import dag", async () => {
    const cases: Array<[string, string]> = [
      ["clients/macos/Sources/WorkshopKit/Bad.swift", "import SwiftUI\n"],
      ["clients/macos/Sources/WorkshopKit/Bad.swift", "import AppKit\n"],
      ["clients/macos/Sources/WorkshopKit/Bad.swift", "import WorkshopUI\n"],
      ["clients/macos/Sources/WorkshopKit/Bad.swift", "import WorkshopFeatures\n"],
      ["clients/macos/Sources/WorkshopKit/Bad.swift", "import WorkshopApp\n"],
      ["clients/macos/Sources/WorkshopUI/Bad.swift", "import WorkshopKit\n"],
      ["clients/macos/Sources/WorkshopUI/Bad.swift", "@testable import WorkshopFeatures\n"],
      ["clients/macos/Sources/WorkshopUI/Bad.swift", "import WorkshopApp\n"],
      ["clients/macos/Sources/WorkshopFeatures/Bad.swift", "import struct WorkshopApp.Main\n"],
    ];
    for (const [file, text] of cases) {
      const found = await run({ ...base(), [file]: text });
      expect(found.some((x) => x.file === file && x.rule === "swift-layers")).toBe(true);
    }
  });
  it("rejects legacy swiftui apis with word boundaries", async () => {
    const tokens = ["ObservableObject", "@Published", "@StateObject", "@EnvironmentObject"];
    for (const token of tokens) {
      const file = "clients/macos/Sources/WorkshopFeatures/State.swift";
      const found = await run({ ...base(), [file]: `final class State { ${token} var count = 0 }\n` });
      expect(found.some((x) => x.file === file && x.rule === "swift-hygiene")).toBe(true);
    }
    const clean = {
      ...base(),
      "clients/macos/Sources/WorkshopFeatures/State.swift":
        'struct MyObservableObject {}\nlet text = "ObservableObject @Published"\n',
    };
    expect((await run(clean)).some((x) => x.rule === "swift-hygiene")).toBe(false);
  });
  it("restricts appkit and nsviewrepresentable to bridge and app", async () => {
    const blocked = [
      ["clients/macos/Sources/WorkshopFeatures/Bad.swift", "import AppKit\n"],
      ["clients/macos/Sources/WorkshopFeatures/Bad.swift", "struct Bad: NSViewRepresentable {}\n"],
      ["clients/macos/Sources/WorkshopUI/Components/Bad.swift", "import AppKit\n"],
      ["clients/macos/Sources/WorkshopUI/Components/Bad.swift", "struct Bad: NSViewRepresentable {}\n"],
    ];
    for (const [file, text] of blocked) {
      const found = await run({ ...base(), [file]: text });
      expect(found.some((x) => x.file === file && x.rule === "swift-layers")).toBe(true);
    }
  });
  it("activates v2 smoothly without breaking legacy core", async () => {
    const legacy = source("Model.swift", "final class Model: ObservableObject {}\n");
    expect((await run(legacy)).some((x) => x.rule === "swift-hygiene" || x.rule === "swift-layers")).toBe(false);
    expect((await run(legacy, true)).some((x) => x.file === "clients/macos/Sources/WorkshopCore")).toBe(true);
    process.env.GUARD_MACOS_V2 = "1";
    expect((await run(legacy)).some((x) => x.file === "clients/macos/Sources/WorkshopCore")).toBe(true);
    delete process.env.GUARD_MACOS_V2;
    const mixed = {
      ...legacy,
      "clients/macos/Sources/WorkshopKit/New.swift": "struct New {}\n",
    };
    expect((await run(mixed)).some((x) => x.file === "clients/macos/Sources/WorkshopCore")).toBe(true);
    const other = {
      ...legacy,
      "clients/macos/Sources/WorkshopUI/New.swift": "struct New {}\n",
    };
    expect((await run(other)).some((x) => x.file === "clients/macos/Sources/WorkshopCore")).toBe(true);
  });
});
