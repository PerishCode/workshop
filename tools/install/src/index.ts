import { artifacts } from "./artifacts.js";
import type { Deps, Signer } from "./codesign.js";
import { homedir } from "node:os";
import { spawnSync } from "node:child_process";
import { cp, lstat, mkdir, readdir, readlink, rename, rm, stat, symlink, unlink } from "node:fs/promises";
import path from "node:path";
import { merge } from "./merge.js";
import { agents, inside, state } from "@workshop/template";

export type Options = {
  bin?: string;
  app?: string;
  web?: string;
  chrome?: string;
  target?: string;
  root: string;
  state: string;
  agents: string[];
  verify: boolean;
  build: boolean;
  sign?: Signer | false;
  signdeps?: Deps;
  macos?: string;
  macosonly?: boolean;
};

export type Report = {
  binaries: string[];
  app: boolean;
  web: boolean;
  chrome: boolean;
  macos?: boolean;
  skills: string[];
  merged: string[];
  linked: string[];
  kept: string[];
  pruned: string[];
  conflicts: string[];
};

export async function install(options: Options): Promise<Report> {
  if (options.verify) {
    const guard = path.join(options.root, "tools", "guard", "bin", "guard.mjs");
    const result = spawnSync(process.execPath, [guard, options.root], { stdio: "inherit" });
    if (result.status !== 0) throw new Error("guard failed; fix the issues before installing");
  }

  const source = path.join(options.root, "skills");
  if (options.macosonly) {
    const installed = await artifacts(options);
    return { ...installed, skills: [], merged: [], linked: [], kept: [], pruned: [], conflicts: [] };
  }
  const skills = (await readdir(source, { withFileTypes: true }))
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort();
  const installed = await artifacts(options);
  if (installed.web && options.web) {
    await snapshot(path.join(options.root, "apps", "web", "dist"), options.web, async () => {});
  }
  if (installed.chrome && options.chrome) {
    await snapshot(path.join(options.root, "embeds", "chrome", "dist"), options.chrome, async () => {});
  }
  const merged = await snapshot(source, options.state, (staging) => merge(options.root, staging, options.build));

  const report: Report = { ...installed, skills, merged, linked: [], kept: [], pruned: [], conflicts: [] };
  for (const agent of options.agents) {
    await mkdir(agent, { recursive: true });
    for (const skill of skills) {
      const link = path.join(agent, skill);
      report[await place(link, path.join(options.state, skill), options)].push(link);
    }
    for (const entry of await readdir(agent)) {
      if (skills.includes(entry)) continue;
      const link = path.join(agent, entry);
      const target = await resolve(link);
      if (target && inside(target, options.state)) {
        await unlink(link);
        report.pruned.push(link);
      }
    }
  }
  return report;
}

async function snapshot<T>(source: string, dir: string, prepare: (staging: string) => Promise<T>): Promise<T> {
  const staging = `${dir}.staging`;
  const previous = `${dir}.previous`;
  await rm(staging, { recursive: true, force: true });
  await rm(previous, { recursive: true, force: true });
  await mkdir(path.dirname(dir), { recursive: true });
  await cp(source, staging, { recursive: true });
  let result: T;
  try {
    result = await prepare(staging);
  } catch (error) {
    await rm(staging, { recursive: true, force: true });
    throw error;
  }
  const replaced = await exists(dir);
  if (replaced) await rename(dir, previous);
  try {
    await rename(staging, dir);
  } catch (error) {
    if (replaced) await rename(previous, dir);
    await rm(staging, { recursive: true, force: true });
    throw error;
  }
  if (replaced) await rm(previous, { recursive: true, force: true });
  return result;
}

async function place(link: string, target: string, options: Options): Promise<"linked" | "kept" | "conflicts"> {
  let info;
  try {
    info = await lstat(link);
  } catch {
    await symlink(target, link);
    return "linked";
  }
  if (!info.isSymbolicLink()) return "conflicts";
  const current = await resolve(link);
  if (current === target) return "kept";
  const indirect =
    current &&
    options.agents.some((agent) => current === path.join(agent, path.basename(link))) &&
    (await resolve(current)) === target;
  if (indirect || (current && inside(current, options.state)) || !(await exists(link))) {
    await unlink(link);
    await symlink(target, link);
    return "linked";
  }
  return "conflicts";
}

async function resolve(link: string): Promise<string | null> {
  try {
    if (!(await lstat(link)).isSymbolicLink()) return null;
    return path.resolve(path.dirname(link), await readlink(link));
  } catch {
    return null;
  }
}

async function exists(target: string): Promise<boolean> {
  try {
    await stat(target);
    return true;
  } catch {
    return false;
  }
}

export type Flags = {
  webonly: boolean;
  binonly: boolean;
  upgrade: boolean;
  macosonly: boolean;
};

export function parseflags(argv: string[]): Flags {
  const flags: Flags = { webonly: false, binonly: false, upgrade: false, macosonly: false };
  for (let index = 0; index < argv.length; index++) {
    const arg = argv[index];
    if (arg === "--web-only") flags.webonly = true;
    else if (arg === "--bin-only") flags.binonly = true;
    else if (arg === "--upgrade") flags.upgrade = true;
    else if (arg === "--macos-only") flags.macosonly = true;
    else if (arg === "--client") {
      const client = argv[++index];
      if (client !== "macos") throw new Error(`unknown client: ${client ?? ""}`);
      flags.macosonly = true;
    } else if (arg === "--client=macos") flags.macosonly = true;
    else if (arg.startsWith("--client=")) throw new Error(`unknown client: ${arg.slice(9)}`);
    else throw new Error(`unknown install flag: ${arg}`);
  }
  if (flags.webonly && flags.binonly) {
    throw new Error("--web-only cannot be combined with --bin-only");
  }
  if (flags.webonly && flags.macosonly) throw new Error("--web-only cannot be combined with --macos-only");
  if (flags.binonly && flags.macosonly) throw new Error("--bin-only cannot be combined with --macos-only");
  if (flags.upgrade && flags.macosonly) throw new Error("--macos-only cannot be combined with --upgrade");
  return flags;
}

export function upgradeargs(output: string): string[] {
  let ready = false;
  try {
    ready = JSON.parse(output)?.hot_upgrade_ready === true;
  } catch {
    ready = false;
  }
  return ready ? ["daemon", "upgrade", "--no-wait"] : ["daemon", "upgrade", "--when-idle", "--no-wait"];
}

export async function main(root: string, argv: string[] = []): Promise<number> {
  const flags = parseflags(argv);
  if (flags.macosonly && process.platform !== "darwin") throw new Error("--macos-only requires macOS");
  const bin = flags.webonly ? undefined : path.join(homedir(), ".local", "bin");
  const app = flags.webonly ? undefined : path.join(path.dirname(state()), "WorkshopDaemon.app");
  const web = flags.binonly ? undefined : path.join(path.dirname(state()), "web");
  const chrome = flags.binonly ? undefined : path.join(path.dirname(state()), "embeds", "chrome");
  const macos = flags.macosonly
    ? path.join(homedir(), "Applications", "Workshop.app")
    : process.platform === "darwin" && process.env.WORKSHOP_SKIP_MACOS_APP !== "1" && !flags.webonly && !flags.binonly
      ? path.join(homedir(), "Applications", "Workshop.app")
      : undefined;
  const report = await install({
    root,
    bin,
    app,
    web,
    chrome,
    state: state(),
    agents: agents(),
    verify: true,
    build: true,
    macos,
    macosonly: flags.macosonly,
  });
  for (const binary of report.binaries) console.log(`  installed ${binary}`);
  if (report.app && app) console.log(`  installed ${app}`);
  if (report.web && web) console.log(`  installed ${web}`);
  if (report.chrome && chrome) console.log(`  installed ${chrome}`);
  if (report.macos && macos) console.log(`  installed ${macos}`);
  if (!flags.macosonly) console.log(`install: ${report.skills.length} skill(s) → ${state()}`);
  for (const item of report.merged) console.log(`  merged  ${item}`);
  for (const link of report.linked) console.log(`  linked  ${link}`);
  for (const link of report.pruned) console.log(`  pruned  ${link}`);
  for (const link of report.conflicts)
    console.error(`  conflict ${link} (not a link into the state dir; left untouched)`);
  if (flags.upgrade && report.binaries.length > 0 && bin) {
    const cli = path.join(bin, "workshop");
    const probe = spawnSync(cli, ["daemon", "status"], { encoding: "utf8" });
    const args = upgradeargs(probe.status === 0 ? probe.stdout : "");
    const hot = !args.includes("--when-idle");
    const result = spawnSync(cli, args, { encoding: "utf8" });
    if (result.status === 0)
      console.log(hot ? "  upgraded daemon (hot upgrade)" : "  queued  daemon upgrade (--when-idle)");
    else console.log("  skipped daemon upgrade (workshopd not running or busy)");
  }
  return report.conflicts.length > 0 ? 1 : 0;
}
