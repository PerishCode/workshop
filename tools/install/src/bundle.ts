import { chmod, copyFile, mkdir, mkdtemp, rename, rm, stat, writeFile } from "node:fs/promises";
import path from "node:path";
import {
  bundleid,
  codesign,
  defaultrun,
  signmode,
  verifysignature,
  type Deps,
  type Mode,
  type Signed,
  type Signer,
} from "./codesign.js";
import { canskip, digestfile, digesttext, type Manifest } from "./manifest.js";

export function infoplist(): string {
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0">',
    "<dict>",
    "  <key>CFBundleIdentifier</key>",
    "  <string>work.perish.workshopd</string>",
    "  <key>CFBundleExecutable</key>",
    "  <string>workshopd</string>",
    "  <key>CFBundleName</key>",
    "  <string>WorkshopDaemon</string>",
    "  <key>CFBundlePackageType</key>",
    "  <string>APPL</string>",
    "  <key>CFBundleShortVersionString</key>",
    "  <string>0.1.0</string>",
    "  <key>CFBundleVersion</key>",
    "  <string>1</string>",
    "  <key>LSUIElement</key>",
    "  <true/>",
    "</dict>",
    "</plist>",
    "",
  ].join("\n");
}

async function exists(target: string): Promise<boolean> {
  try {
    await stat(target);
    return true;
  } catch {
    return false;
  }
}

async function swapbundle(staged: string, app: string): Promise<void> {
  const previous = `${app}.previous`;
  await rm(previous, { recursive: true, force: true });
  const replaced = await exists(app);
  if (replaced) await rename(app, previous);
  try {
    await rename(staged, app);
  } catch (error) {
    if (replaced) await rename(previous, app);
    throw error;
  }
  if (replaced) await rm(previous, { recursive: true, force: true });
}

function resolveargmode(sign: Signer | false | undefined, signdeps: Deps | undefined): Mode | null {
  if (sign === false) return { active: false, identity: "", adhoc: false };
  if (sign === undefined) return signmode(signdeps);
  return null;
}

export async function installbundle(
  source: string,
  app: string,
  manifest: Manifest,
  sign: Signer | false | undefined,
  signdeps: Deps | undefined,
): Promise<{ installed: boolean; changed: boolean }> {
  const sourcesha = await digestfile(source);
  if (!sourcesha) return { installed: false, changed: false };
  const plistxml = infoplist();
  const plistsha = digesttext(plistxml);
  const mode = resolveargmode(sign, signdeps);
  const targetbin = path.join(app, "Contents", "MacOS", "workshopd");
  const targetplist = path.join(app, "Contents", "Info.plist");
  if (mode !== null) {
    const installedsha = await digestfile(targetbin);
    const currentplist = await digestfile(targetplist);
    const match = currentplist === plistsha && canskip(manifest[app], sourcesha, installedsha, mode, plistsha);
    const valid = !mode.active || verifysignature(signdeps?.run ?? defaultrun, app, bundleid(app));
    if (match && valid) return { installed: true, changed: false };
  }
  await mkdir(path.dirname(app), { recursive: true });
  const staging = await mkdtemp(path.join(path.dirname(app), ".workshop-app-"));
  try {
    const staged = path.join(staging, path.basename(app));
    const macos = path.join(staged, "Contents", "MacOS");
    await mkdir(macos, { recursive: true });
    const binpath = path.join(macos, "workshopd");
    await copyFile(source, binpath);
    await chmod(binpath, 0o755);
    await writeFile(path.join(staged, "Contents", "Info.plist"), plistxml, { mode: 0o644 });
    let signed: Signed | undefined;
    if (sign !== false) {
      const signer = sign ?? ((files: string[]) => codesign(files, signdeps));
      const results = await signer([staged]);
      signed = results[0];
    }
    await swapbundle(staged, app);
    const finalsha = (await digestfile(targetbin)) ?? sourcesha;
    manifest[app] = {
      source: sourcesha,
      installed: finalsha,
      identity: signed && !signed.skipped ? signed.identity : "",
      adhoc: signed && !signed.skipped ? signed.adhoc : false,
      plist: plistsha,
    };
  } finally {
    await rm(staging, { recursive: true, force: true });
  }
  return { installed: true, changed: true };
}

export function appplist(): string {
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    '<plist version="1.0"><dict>',
    "<key>CFBundleIdentifier</key><string>work.perish.workshop.app</string>",
    "<key>CFBundleName</key><string>Workshop</string>",
    "<key>CFBundleDisplayName</key><string>Workshop</string>",
    "<key>CFBundleExecutable</key><string>WorkshopApp</string>",
    "<key>CFBundlePackageType</key><string>APPL</string>",
    "<key>CFBundleShortVersionString</key><string>0.1.0</string>",
    "<key>CFBundleVersion</key><string>0.1.0</string>",
    "<key>LSMinimumSystemVersion</key><string>14.0</string>",
    "<key>NSHighResolutionCapable</key><true/>",
    "</dict></plist>",
    "",
  ].join("\n");
}

export async function appbundle(
  source: string,
  app: string,
  manifest: Manifest,
  sign: Signer | false | undefined,
  signdeps: Deps | undefined,
  icon?: string,
): Promise<{ installed: boolean; changed: boolean }> {
  const sourcesha = await digestfile(source);
  if (!sourcesha) return { installed: false, changed: false };
  const hasicon = Boolean(icon && (await exists(icon)));
  const plistxml = hasicon
    ? appplist().replace("</dict>", "<key>CFBundleIconFile</key><string>AppIcon</string></dict>")
    : appplist();
  const mode = resolveargmode(sign, signdeps);
  const targetbin = path.join(app, "Contents", "MacOS", "WorkshopApp");
  const plist = path.join(app, "Contents", "Info.plist");
  const targeticon = path.join(app, "Contents", "Resources", "AppIcon.icns");
  if (mode !== null) {
    const installedsha = await digestfile(targetbin);
    const iconmatch = hasicon
      ? (await digestfile(targeticon)) === (await digestfile(icon!))
      : !(await exists(targeticon));
    const valid = !mode.active || verifysignature(signdeps?.run ?? defaultrun, app, bundleid(app));
    const match =
      (await digestfile(plist)) === digesttext(plistxml) &&
      iconmatch &&
      canskip(manifest[app], sourcesha, installedsha, mode, digesttext(plistxml));
    if (match && valid) return { installed: true, changed: false };
  }
  await mkdir(path.dirname(app), { recursive: true });
  const staging = await mkdtemp(path.join(path.dirname(app), ".workshop-app-"));
  try {
    const staged = path.join(staging, path.basename(app));
    const macos = path.join(staged, "Contents", "MacOS");
    const resources = path.join(staged, "Contents", "Resources");
    await mkdir(macos, { recursive: true });
    await copyFile(source, path.join(macos, "WorkshopApp"));
    await chmod(path.join(macos, "WorkshopApp"), 0o755);
    await writeFile(path.join(staged, "Contents", "Info.plist"), plistxml, { mode: 0o644 });
    if (hasicon && icon) {
      await mkdir(resources, { recursive: true });
      await copyFile(icon, path.join(resources, "AppIcon.icns"));
    }
    let signed: Signed | undefined;
    if (sign !== false) {
      const signer = sign ?? ((files: string[]) => codesign(files, signdeps));
      signed = (await signer([staged]))[0];
    }
    await swapbundle(staged, app);
    manifest[app] = {
      source: sourcesha,
      installed: (await digestfile(targetbin)) ?? "",
      plist: await digesttext(plistxml),
      identity: signed && !signed.skipped ? signed.identity : "",
      adhoc: signed && !signed.skipped ? signed.adhoc : false,
    };
  } finally {
    await rm(staging, { recursive: true, force: true });
  }
  return { installed: true, changed: true };
}
