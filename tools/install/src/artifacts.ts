import { spawnSync } from "node:child_process";
import { chmod, copyFile, mkdir, mkdtemp, rename, rm, stat } from "node:fs/promises";
import path from "node:path";
import { appbundle, installbundle } from "./bundle.js";
import {
  bundleid,
  codesign,
  defaultrun,
  registerapp,
  signmode,
  verifysignature,
  type Mode,
  type Signed,
} from "./codesign.js";
import type { Options } from "./index.js";
import { canskip, digestfile, manifestpath, readmanifest, writemanifest, type Manifest } from "./manifest.js";

type Pending = {
  name: string;
  source: string;
  target: string;
  sourcesha: string;
};

function run(root: string, command: string, args: string[]) {
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} ${args.join(" ")} failed`);
}

async function present(source: string, required: boolean, directory = false) {
  const info = await stat(source).catch((error) => {
    if (required || error.code !== "ENOENT") throw error;
  });
  if (!info) return false;
  if (directory ? !info.isDirectory() : !info.isFile()) throw new Error(`Invalid artifact: ${source}`);
  return true;
}

export function releasedir(root: string, target = process.env.CARGO_TARGET_DIR): string {
  const dir = target?.trim();
  return path.join(dir ? path.resolve(root, dir) : path.join(root, "target"), "release");
}

function resolveargmode(options: Options): Mode | null {
  if (options.sign === false) return { active: false, identity: "", adhoc: false };
  if (options.sign === undefined) return signmode(options.signdeps);
  return null;
}

async function collectpending(
  bin: string,
  release: string,
  options: Options,
  manifest: Manifest,
  mode: Mode | null,
): Promise<{ binaries: string[]; pending: Pending[] }> {
  const binaries: string[] = [];
  const pending: Pending[] = [];
  const runner = options.signdeps?.run ?? defaultrun;
  for (const name of ["workshopd", "workshop", "lathe"]) {
    const source = path.join(release, name);
    if (!(await present(source, options.build))) continue;
    const target = path.join(bin, name);
    binaries.push(target);
    const sourcesha = await digestfile(source);
    if (!sourcesha) continue;
    if (mode !== null) {
      const installedsha = await digestfile(target);
      const match = canskip(manifest[target], sourcesha, installedsha, mode);
      const valid = !mode.active || verifysignature(runner, target, bundleid(target));
      if (match && valid) continue;
    }
    pending.push({ name, source, target, sourcesha });
  }
  return { binaries, pending };
}

async function stagebins(bin: string, pending: Pending[], options: Options, manifest: Manifest): Promise<void> {
  await mkdir(bin, { recursive: true });
  const staging = await mkdtemp(path.join(bin, ".workshop-"));
  try {
    const staged: { next: string; item: Pending }[] = [];
    for (const item of pending) {
      const next = path.join(staging, item.name);
      await copyFile(item.source, next);
      await chmod(next, 0o755);
      staged.push({ next, item });
    }
    let signed: Signed[] = [];
    if (options.sign !== false && staged.length > 0) {
      const signer = options.sign ?? ((files: string[]) => codesign(files, options.signdeps));
      signed = await signer(staged.map((entry) => entry.next));
    }
    for (let index = 0; index < staged.length; index++) {
      const { next, item } = staged[index];
      const info = signed[index];
      await rename(next, item.target);
      const finalsha = (await digestfile(item.target)) ?? item.sourcesha;
      manifest[item.target] = {
        source: item.sourcesha,
        installed: finalsha,
        identity: info && !info.skipped ? info.identity : "",
        adhoc: info && !info.skipped ? info.adhoc : false,
      };
    }
  } finally {
    await rm(staging, { recursive: true, force: true });
  }
}

export async function artifacts(options: Options) {
  const { root, bin, app, web, chrome, target, build, macos } = options;
  if (options.macosonly && macos) {
    if (build) run(path.join(root, "clients", "macos"), "swift", ["build", "-c", "release"]);
    const source = path.join(root, "clients", "macos", ".build", "release", "WorkshopApp");
    const targetapp = macos;
    const manifest = await readmanifest(manifestpath(options.state));
    const packaged = await appbundle(
      source,
      targetapp,
      manifest,
      options.sign,
      options.signdeps,
      path.join(root, "clients", "macos", "Resources", "AppIcon.icns"),
    );
    if (packaged.installed && packaged.changed) await writemanifest(manifestpath(options.state), manifest);
    if (
      packaged.installed &&
      (packaged.changed || options.macosonly) &&
      (options.signdeps?.platform ?? process.platform) === "darwin"
    )
      registerapp(targetapp, options.signdeps);
    return { binaries: [], app: false, macos: packaged.installed, web: false, chrome: false };
  }
  if (build && (bin || app))
    run(root, "cargo", ["build", "--release", "-p", "workshopd", "-p", "workshop", "-p", "lathe"]);
  if (build && web) run(root, "pnpm", ["--filter", "@workshop/web", "build"]);
  if (build && chrome) run(root, "pnpm", ["--filter", "@workshop/chrome", "build"]);
  const dist = path.join(root, "apps", "web", "dist");
  const available = web && (await present(dist, build, true));
  const extension = chrome && (await present(path.join(root, "embeds", "chrome", "dist"), build, true));
  const release = releasedir(root, target);
  const file = manifestpath(options.state);
  const manifest = bin || app ? await readmanifest(file) : {};
  let dirty = false;
  let binaries: string[] = [];
  if (bin) {
    const mode = resolveargmode(options);
    const collected = await collectpending(bin, release, options, manifest, mode);
    binaries = collected.binaries;
    if (collected.pending.length > 0) {
      await stagebins(bin, collected.pending, options, manifest);
      dirty = true;
    }
  }
  let bundled = false;
  if (app && (await present(path.join(release, "workshopd"), build))) {
    const res = await installbundle(path.join(release, "workshopd"), app, manifest, options.sign, options.signdeps);
    bundled = res.installed;
    if (res.changed) dirty = true;
  }
  let packaged = false;
  if (
    macos &&
    (options.signdeps?.platform ?? process.platform) === "darwin" &&
    (await present(path.join(root, "clients", "macos", "Package.swift"), false))
  ) {
    if (build) run(path.join(root, "clients", "macos"), "swift", ["build", "-c", "release"]);
    const res = await appbundle(
      path.join(root, "clients", "macos", ".build", "release", "WorkshopApp"),
      macos,
      manifest,
      options.sign,
      options.signdeps,
      path.join(root, "clients", "macos", "Resources", "AppIcon.icns"),
    );
    packaged = res.installed;
    if (res.changed) dirty = true;
    if (res.changed) registerapp(macos, options.signdeps);
  }
  if (dirty) await writemanifest(file, manifest);
  return { binaries, app: bundled, macos: packaged, web: Boolean(available), chrome: Boolean(extension) };
}
