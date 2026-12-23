import { spawnSync } from "node:child_process";
import { appendFileSync, statSync } from "node:fs";
import { lstat, mkdir, mkdtemp, readFile, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";
import { agents } from "@workshop/template";
import { appbundle, infoplist } from "@/bundle";
import { certname, type Command, type Runner } from "@/codesign";
import { install, type Options } from "@/index";
import { manifestpath, readmanifest } from "@/manifest";

const hash = "4D3288287E10147E78FE145B767021673D881118";
const ok = (stdout = "", stderr = ""): Command => ({ status: 0, stdout, stderr });
const fail = (stderr = "bad"): Command => ({ status: 1, stdout: "", stderr });

let base: string;
let options: Options;

async function setuprelease(daemon = "daemon-v1", cli = "cli-v1"): Promise<string> {
  const skilldir = path.join(options.root, "skills", "workshop");
  const release = path.join(options.root, "target", "release");
  await mkdir(skilldir, { recursive: true });
  await mkdir(release, { recursive: true });
  await writeFile(path.join(skilldir, "SKILL.md"), "ok\n");
  await writeFile(path.join(release, "workshopd"), daemon);
  await writeFile(path.join(release, "workshop"), cli);
  return release;
}

function mockrunner(state: { trusted: boolean; valid: boolean; signed: string[][] }): Runner {
  return (command, args) => {
    if (command === "/usr/bin/security" && args[0] === "find-identity") {
      if (state.trusted) return ok(`  1) ${hash} "${certname}"\n`);
      if (args.includes("-v")) return ok("     0 valid identities found\n");
      return ok(`  1) ${hash} "${certname}" (CSSMERR_TP_NOT_TRUSTED)\n`);
    }
    if (command === "/usr/bin/codesign" && args[0] === "--force") {
      state.signed.push(args);
      const target = args[args.length - 1];
      const exe = target.endsWith(".app") ? path.join(target, "Contents", "MacOS", "workshopd") : target;
      if (statSync(exe).isFile()) appendFileSync(exe, `:sig=${args[2]}`);
      return ok();
    }
    if (command === "/usr/bin/codesign" && args[0] === "--verify") {
      return state.valid ? ok() : fail("invalid");
    }
    if (command === "/usr/bin/codesign" && args[0] === "-dv") {
      const target = args[args.length - 1];
      const name = path.basename(target);
      const id = name === "workshop" ? "work.perish.workshop" : "work.perish.workshopd";
      return ok("", `Identifier=${id}\n`);
    }
    return ok();
  };
}

beforeEach(async () => {
  base = await mkdtemp(path.join(tmpdir(), "bundle-"));
  options = {
    root: path.join(base, "repo"),
    state: path.join(base, "state", "workshop", "skills"),
    agents: agents(base),
    target: "",
    verify: false,
    build: false,
  };
});

describe("bundle and idempotent skip", () => {
  it("replaces the GUI bundle when its source bytes change", async () => {
    const source = path.join(base, "WorkshopApp");
    const app = path.join(base, "Applications", "Workshop.app");
    const manifest = {};
    await writeFile(source, "app-v1");
    expect(await appbundle(source, app, manifest, false, undefined)).toEqual({ installed: true, changed: true });
    const plist = await readFile(path.join(app, "Contents", "Info.plist"), "utf8");
    expect(plist).toContain("work.perish.workshop.app");
    expect(plist).toContain("WorkshopApp");
    expect(plist).toContain("NSHighResolutionCapable");
    expect(plist).not.toContain("LSUIElement");
    expect(await appbundle(source, app, manifest, false, undefined)).toEqual({ installed: true, changed: false });
    await writeFile(source, "app-v2");
    expect(await appbundle(source, app, manifest, false, undefined)).toEqual({ installed: true, changed: true });
    expect(await readFile(path.join(app, "Contents", "MacOS", "WorkshopApp"), "utf8")).toBe("app-v2");
  });

  it("builds valid headless WorkshopDaemon.app bundle and preserves inode on identical reinstall", async () => {
    await setuprelease();
    const bin = path.join(base, "bin");
    const app = path.join(base, "state", "workshop", "WorkshopDaemon.app");
    const mock = { trusted: true, valid: true, signed: [] as string[][] };
    const signdeps = { platform: "darwin" as const, env: {}, run: mockrunner(mock), warn: () => {} };

    const first = await install({ ...options, bin, app, signdeps });
    expect(first.app).toBe(true);
    expect(first.binaries).toEqual([path.join(bin, "workshopd"), path.join(bin, "workshop")]);
    expect(mock.signed).toHaveLength(3);

    const appbin = path.join(app, "Contents", "MacOS", "workshopd");
    const plistfile = path.join(app, "Contents", "Info.plist");
    expect((await lstat(appbin)).mode & 0o777).toBe(0o755);
    expect(await readFile(plistfile, "utf8")).toBe(infoplist());
    expect(await readFile(plistfile, "utf8")).toContain("<string>work.perish.workshopd</string>");
    expect(await readFile(plistfile, "utf8")).toContain("<key>LSUIElement</key>");
    if (process.platform === "darwin") {
      const lint = spawnSync("/usr/bin/plutil", ["-lint", plistfile], { encoding: "utf8" });
      expect(lint.status).toBe(0);
    }

    const manifest = await readmanifest(manifestpath(options.state));
    const binentry = manifest[path.join(bin, "workshopd")];
    const appentry = manifest[app];
    expect(binentry.source).not.toBe(binentry.installed);
    expect(binentry.identity).toBe(hash);
    expect(binentry.adhoc).toBe(false);
    expect(appentry.plist).toBeTruthy();

    const binino = (await stat(path.join(bin, "workshopd"))).ino;
    const appino = (await stat(appbin)).ino;
    mock.signed.length = 0;

    const second = await install({ ...options, bin, app, signdeps });
    expect(second.app).toBe(true);
    expect(mock.signed).toHaveLength(0);
    expect((await stat(path.join(bin, "workshopd"))).ino).toBe(binino);
    expect((await stat(appbin)).ino).toBe(appino);

    await setuprelease("daemon-v2", "cli-v1");
    const third = await install({ ...options, bin, app, signdeps });
    expect(third.app).toBe(true);
    expect(mock.signed).toHaveLength(2);
    expect((await stat(path.join(bin, "workshopd"))).ino).not.toBe(binino);
    expect((await stat(appbin)).ino).not.toBe(appino);
  });

  it("re-signs when upgrading from ad-hoc to trusted identity or when verification fails", async () => {
    await setuprelease();
    const bin = path.join(base, "bin");
    const app = path.join(base, "state", "workshop", "WorkshopDaemon.app");
    const mock = { trusted: false, valid: true, signed: [] as string[][] };
    const signdeps = { platform: "darwin" as const, env: {}, run: mockrunner(mock), warn: () => {} };

    await install({ ...options, bin, app, signdeps });
    expect(mock.signed).toHaveLength(3);
    const adhocmanifest = await readmanifest(manifestpath(options.state));
    expect(adhocmanifest[path.join(bin, "workshopd")].adhoc).toBe(true);
    expect(adhocmanifest[app].adhoc).toBe(true);

    mock.trusted = true;
    mock.signed.length = 0;
    await install({ ...options, bin, app, signdeps });
    expect(mock.signed).toHaveLength(3);
    const trustedmanifest = await readmanifest(manifestpath(options.state));
    expect(trustedmanifest[path.join(bin, "workshopd")].adhoc).toBe(false);
    expect(trustedmanifest[path.join(bin, "workshopd")].identity).toBe(hash);
    expect(trustedmanifest[app].adhoc).toBe(false);

    mock.valid = false;
    mock.signed.length = 0;
    await install({ ...options, bin, app, signdeps });
    expect(mock.signed).toHaveLength(3);
  });
});
