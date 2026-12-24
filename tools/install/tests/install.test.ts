import { lstat, mkdir, mkdtemp, readFile, readlink, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";
import { agents } from "@workshop/template";
import { releasedir } from "@/artifacts";
import { install, parseflags, upgradeargs, type Options } from "@/index";

let base: string;
let options: Options;

async function write(name: string, body = "x\n"): Promise<void> {
  const dir = path.join(options.root, "skills", name);
  await mkdir(dir, { recursive: true });
  await writeFile(path.join(dir, "SKILL.md"), body);
}

beforeEach(async () => {
  base = await mkdtemp(path.join(tmpdir(), "install-"));
  options = {
    root: path.join(base, "repo"),
    state: path.join(base, "state", "workshop", "skills"),
    agents: agents(base),
    target: "",
    verify: false,
    build: false,
    sign: false,
  };
});

describe("install", () => {
  it("snapshots skills and links them into every agent dir", async () => {
    await write("alpha", "v1\n");
    const report = await install(options);
    expect(report.skills).toEqual(["alpha"]);
    expect(await readFile(path.join(options.state, "alpha", "SKILL.md"), "utf8")).toBe("v1\n");
    for (const agent of options.agents) {
      expect(await readlink(path.join(agent, "alpha"))).toBe(path.join(options.state, "alpha"));
    }
  });

  it("refreshes the snapshot and keeps existing links on reinstall", async () => {
    await write("alpha", "v1\n");
    await install(options);
    await write("alpha", "v2\n");
    const report = await install(options);
    expect(report.kept).toHaveLength(2);
    expect(await readFile(path.join(options.agents[0], "alpha", "SKILL.md"), "utf8")).toBe("v2\n");
  });

  it("upgrades all agents to one workshop entry and preserves foreign skills", async () => {
    const retired = ["feishu-rhythm", "local-rhythm", "ops-rhythm", "plane-rhythm"];
    await write("workshop");
    for (const name of retired) await write(name);
    await install(options);
    const foreign = path.join(base, "foreign");
    await mkdir(foreign);
    for (const agent of options.agents) await symlink(foreign, path.join(agent, "foreign"));
    for (const name of retired) await rm(path.join(options.root, "skills", name), { recursive: true });
    const guides = path.join(options.root, "skills", "workshop", "references", "ops");
    await mkdir(guides, { recursive: true });
    await writeFile(path.join(guides, "index.md"), "Ops guide\n");
    const report = await install(options);
    expect(report.skills).toEqual(["workshop"]);
    expect(report.pruned).toEqual(options.agents.flatMap((agent) => retired.map((name) => path.join(agent, name))));
    for (const agent of options.agents) {
      expect(await readlink(path.join(agent, "workshop"))).toBe(path.join(options.state, "workshop"));
      expect(await readlink(path.join(agent, "foreign"))).toBe(foreign);
      expect(await readFile(path.join(agent, "workshop", "references", "ops", "index.md"), "utf8")).toBe("Ops guide\n");
      for (const name of retired) await expect(lstat(path.join(agent, name))).rejects.toThrow();
    }
  });

  it("replaces the agy link through Codex with a direct snapshot link", async () => {
    await write("workshop");
    const [codex, agy] = options.agents;
    expect(agy).toBe(path.join(base, ".gemini", "antigravity-cli", "skills"));
    await mkdir(agy, { recursive: true });
    const link = path.join(agy, "workshop");
    await symlink(path.join(codex, "workshop"), link);
    const report = await install(options);
    expect(report.linked).toContain(link);
    expect(await readlink(link)).toBe(path.join(options.state, "workshop"));
    await rm(path.join(codex, "workshop"));
    expect(await readFile(path.join(link, "SKILL.md"), "utf8")).toBe("x\n");
  });

  it("replaces dangling links but leaves foreign entries alone", async () => {
    await write("alpha");
    await write("beta");
    const [codex, agy] = options.agents;
    await mkdir(agy, { recursive: true });
    await mkdir(path.join(codex, "beta"), { recursive: true });
    await symlink(path.join(base, "gone", "alpha"), path.join(agy, "alpha"));
    const report = await install(options);
    expect(await readlink(path.join(agy, "alpha"))).toBe(path.join(options.state, "alpha"));
    expect(report.conflicts).toEqual([path.join(codex, "beta")]);
    expect((await lstat(path.join(codex, "beta"))).isDirectory()).toBe(true);
  });

  it("merges bound tools into their skill and renders script placeholders", async () => {
    await write("ops", "Run `node {{script:ops}} status`; see [ops]({{script:ops}}).\n");
    await mkdir(path.join(options.root, "skills", "ops", "references", "deep"), { recursive: true });
    await writeFile(path.join(options.root, "skills", "ops", "references", "deep", "a.md"), "[ops]({{script:ops}})\n");
    const tool = path.join(options.root, "tools", "ops");
    await mkdir(path.join(tool, "dist"), { recursive: true });
    await mkdir(path.join(tool, "bin"), { recursive: true });
    await mkdir(path.join(tool, "resources"), { recursive: true });
    await writeFile(path.join(tool, "package.json"), JSON.stringify({ name: "@workshop/ops", skill: "ops" }));
    await writeFile(path.join(tool, "dist", "index.js"), "export {};\n");
    await writeFile(path.join(tool, "bin", "ops.mjs"), "import '../dist/index.js';\n");
    await writeFile(path.join(tool, "resources", "endpoints.json"), "{}\n");
    await mkdir(path.join(tool, "src"), { recursive: true });
    await writeFile(path.join(tool, "src", "index.ts"), "export {};\n");
    const report = await install(options);
    const merged = path.join(options.state, "ops", "scripts", "ops");
    expect(report.merged).toEqual(["ops/ops"]);
    expect(await readFile(path.join(merged, "package.json"), "utf8")).toBe('{"type":"module"}\n');
    expect(await readFile(path.join(merged, "resources", "endpoints.json"), "utf8")).toBe("{}\n");
    await expect(lstat(path.join(merged, "src"))).rejects.toThrow();
    expect(await readFile(path.join(options.state, "ops", "SKILL.md"), "utf8")).toBe(
      "Run `node scripts/ops/bin/ops.mjs status`; see [ops](scripts/ops/bin/ops.mjs).\n",
    );
    expect(await readFile(path.join(options.state, "ops", "references", "deep", "a.md"), "utf8")).toBe(
      "[ops](../../scripts/ops/bin/ops.mjs)\n",
    );
  });

  it("keeps the previous snapshot when a placeholder cannot be resolved", async () => {
    await write("alpha", "v1\n");
    await install(options);
    await write("alpha", "`{{script:missing}}`\n");
    await expect(install(options)).rejects.toThrow('no tool "missing"');
    expect(await readFile(path.join(options.state, "alpha", "SKILL.md"), "utf8")).toBe("v1\n");
    await expect(lstat(`${options.state}.staging`)).rejects.toThrow();
  });
});

describe("artifacts", () => {
  it("replaces executables, web assets, and chrome extension without retaining stale files", async () => {
    await write("workshop");
    const bin = path.join(base, "bin");
    const web = path.join(base, "web");
    const chrome = path.join(base, "embeds", "chrome");
    const dist = path.join(options.root, "apps", "web", "dist");
    const chromedist = path.join(options.root, "embeds", "chrome", "dist");
    const release = path.join(options.root, "target", "release");
    await mkdir(release, { recursive: true });
    await mkdir(path.join(dist, "assets"), { recursive: true });
    await mkdir(chromedist, { recursive: true });
    const names = ["workshopd", "workshop", "lathe"];
    for (const version of ["first", "second"]) {
      for (const name of names) await writeFile(path.join(release, name), name + version, { mode: 0o600 });
      await writeFile(path.join(dist, "assets", "app.js"), version);
      await writeFile(path.join(chromedist, "manifest.json"), version);
      const report = await install({ ...options, bin, web, chrome });
      expect(report.binaries).toEqual(names.map((name) => path.join(bin, name)));
      expect(report.web).toBe(true);
      expect(report.chrome).toBe(true);
      for (const target of report.binaries) {
        expect(await readFile(target, "utf8")).toBe(path.basename(target) + version);
        expect((await lstat(target)).mode & 0o777).toBe(0o755);
      }
      expect(await readFile(path.join(web, "assets", "app.js"), "utf8")).toBe(version);
      expect(await readFile(path.join(chrome, "manifest.json"), "utf8")).toBe(version);
      await expect(lstat(path.join(web, "obsolete"))).rejects.toMatchObject({ code: "ENOENT" });
      await expect(lstat(path.join(chrome, "obsolete"))).rejects.toMatchObject({ code: "ENOENT" });
      await expect(lstat(web + ".previous")).rejects.toMatchObject({ code: "ENOENT" });
      if (version === "first") {
        await writeFile(path.join(web, "obsolete"), "old");
        await writeFile(path.join(chrome, "obsolete"), "old");
      }
    }
  });

  it("skips missing outputs and preserves existing installations without a build", async () => {
    await write("workshop");
    const bin = path.join(base, "bin");
    const web = path.join(base, "web");
    const release = path.join(options.root, "target", "release");
    await mkdir(release, { recursive: true });
    await mkdir(bin);
    await mkdir(web);
    await writeFile(path.join(web, "index.html"), "old");
    await writeFile(path.join(bin, "workshopd"), "old");
    await writeFile(path.join(release, "workshop"), "new");
    expect(await install(options)).toMatchObject({ binaries: [], web: false, chrome: false });
    const report = await install({ ...options, bin, web });
    expect(report).toMatchObject({ binaries: [path.join(bin, "workshop")], web: false, chrome: false });
    expect(await readFile(path.join(bin, "workshopd"), "utf8")).toBe("old");
    expect(await readFile(path.join(web, "index.html"), "utf8")).toBe("old");
  });

  it("reads release binaries from custom cargo target dir when configured", async () => {
    await write("workshop");
    const bin = path.join(base, "bin");
    const shared = path.join(base, "shared-cargo");
    const release = path.join(shared, "release");
    await mkdir(release, { recursive: true });
    await writeFile(path.join(release, "workshop"), "shared-cli");
    await writeFile(path.join(release, "workshopd"), "shared-daemon");
    const report = await install({ ...options, bin, target: shared });
    expect(report.binaries).toEqual([path.join(bin, "workshopd"), path.join(bin, "workshop")]);
    expect(await readFile(path.join(bin, "workshop"), "utf8")).toBe("shared-cli");
    expect(await readFile(path.join(bin, "workshopd"), "utf8")).toBe("shared-daemon");
    expect(releasedir(options.root, "")).toBe(path.join(options.root, "target", "release"));
    expect(releasedir(options.root, "custom/cache")).toBe(path.join(options.root, "custom", "cache", "release"));
    expect(releasedir(options.root, shared)).toBe(release);
  });

  it("chooses hot or idle-queued upgrade arguments from daemon status", () => {
    const cold = ["daemon", "upgrade", "--when-idle", "--no-wait"];
    expect(upgradeargs(JSON.stringify({ hot_upgrade_ready: true }))).toEqual(["daemon", "upgrade", "--no-wait"]);
    expect(upgradeargs(JSON.stringify({ hot_upgrade_ready: false }))).toEqual(cold);
    expect(upgradeargs(JSON.stringify({ status: "ready" }))).toEqual(cold);
    expect(upgradeargs("not json")).toEqual(cold);
    expect(upgradeargs("")).toEqual(cold);
    expect(upgradeargs("null")).toEqual(cold);
  });

  it("signs staged binaries before atomically placing them in bin", async () => {
    await write("workshop");
    const bin = path.join(base, "bin");
    const release = path.join(options.root, "target", "release");
    await mkdir(release, { recursive: true });
    await writeFile(path.join(release, "workshopd"), "daemon-bin");
    await writeFile(path.join(release, "workshop"), "cli-bin");
    const seen: string[] = [];
    const sign = async (files: string[]) => {
      seen.push(...files);
      for (const file of files) expect(path.dirname(file)).not.toBe(bin);
      return files.map((binary) => ({
        binary,
        identifier: `work.perish.${path.basename(binary)}`,
        identity: "mock-id",
        adhoc: false,
        skipped: false,
      }));
    };
    const report = await install({ ...options, bin, sign });
    expect(report.binaries).toEqual([path.join(bin, "workshopd"), path.join(bin, "workshop")]);
    expect(seen.map((file) => path.basename(file))).toEqual(["workshopd", "workshop"]);
  });

  it("parses scope and upgrade flags cleanly", () => {
    expect(parseflags([])).toEqual({ webonly: false, binonly: false, upgrade: false, macosonly: false });
    expect(parseflags(["--web-only"])).toEqual({ webonly: true, binonly: false, upgrade: false, macosonly: false });
    expect(parseflags(["--bin-only", "--upgrade"])).toEqual({
      webonly: false,
      binonly: true,
      upgrade: true,
      macosonly: false,
    });
    expect(parseflags(["--macos-only"])).toEqual({ webonly: false, binonly: false, upgrade: false, macosonly: true });
    expect(parseflags(["--client", "macos"])).toEqual({
      webonly: false,
      binonly: false,
      upgrade: false,
      macosonly: true,
    });
    expect(parseflags(["--client=macos"])).toEqual({ webonly: false, binonly: false, upgrade: false, macosonly: true });
    expect(() => parseflags(["--client", "linux"])).toThrow("unknown client");
    expect(() => parseflags(["--client=linux"])).toThrow("unknown client");
    expect(() => parseflags(["--web-only", "--bin-only"])).toThrow("--web-only cannot be combined");
    expect(() => parseflags(["--web-only", "--macos-only"])).toThrow("--web-only cannot be combined");
    expect(() => parseflags(["--bin-only", "--macos-only"])).toThrow("--bin-only cannot be combined");
    expect(() => parseflags(["--macos-only", "--upgrade"])).toThrow("--macos-only cannot be combined");
    expect(() => parseflags(["--unknown"])).toThrow("unknown install flag");
  });
});
