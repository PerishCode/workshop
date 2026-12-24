import { lstat, mkdir, mkdtemp, readFile, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import { agents } from "@workshop/template";
import { uninstall } from "@/index";

describe("uninstall", () => {
  it("removes only links into the state dir, then the state dir", async () => {
    const base = await mkdtemp(path.join(tmpdir(), "uninstall-"));
    const state = path.join(base, "state", "workshop", "skills");
    const targets = agents(base);
    const agent = path.join(base, ".gemini", "antigravity-cli", "skills");
    await mkdir(path.join(state, "alpha"), { recursive: true });
    await mkdir(path.join(base, "other", "plane-cli"), { recursive: true });
    await mkdir(path.join(agent, "local"), { recursive: true });
    for (const target of targets) {
      await mkdir(target, { recursive: true });
      await symlink(path.join(state, "alpha"), path.join(target, "alpha"));
    }
    await symlink(path.join(base, "other", "plane-cli"), path.join(agent, "plane-cli"));

    const removed = await uninstall({ state, agents: [...targets, path.join(base, "missing")] });

    expect(removed).toEqual(targets.map((target) => path.join(target, "alpha")));
    expect(removed).toHaveLength(2);
    expect((await lstat(path.join(agent, "plane-cli"))).isSymbolicLink()).toBe(true);
    expect((await lstat(path.join(agent, "local"))).isDirectory()).toBe(true);
    await expect(lstat(state)).rejects.toThrow();
  });
});

it("removes only installed artifacts and tolerates repeated removal", async () => {
  const base = await mkdtemp(path.join(tmpdir(), "uninstall-"));
  const state = path.join(base, "skills");
  const bin = path.join(base, "bin");
  const web = path.join(base, "web");
  const app = path.join(base, "WorkshopDaemon.app");
  const manifest = path.join(base, "install.json");
  for (const dir of [state, bin, web, path.join(base, "pki"), path.join(app, "Contents", "MacOS")]) {
    await mkdir(dir, { recursive: true });
  }
  const keep = ["workshop.db", "pki/key", "bin/other"];
  for (const file of [
    ...keep,
    "bin/workshop",
    "bin/workshopd",
    "bin/lathe",
    "web/index.html",
    "WorkshopDaemon.app/Contents/MacOS/workshopd",
    "install.json",
  ]) {
    await writeFile(path.join(base, file), file);
  }
  for (let i = 0; i < 2; i++) {
    await uninstall({ state, bin, app, web, agents: [] });
    for (const target of [
      state,
      web,
      app,
      manifest,
      path.join(bin, "workshop"),
      path.join(bin, "workshopd"),
      path.join(bin, "lathe"),
    ]) {
      await expect(lstat(target)).rejects.toMatchObject({ code: "ENOENT" });
    }
    for (const file of keep) expect(await readFile(path.join(base, file), "utf8")).toBe(file);
  }
});
