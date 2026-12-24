import { homedir } from "node:os";
import { lstat, readdir, readlink, rm, unlink } from "node:fs/promises";
import { agents, inside, state } from "@workshop/template";
import path from "node:path";

export type Options = {
  bin?: string;
  app?: string;
  web?: string;
  state: string;
  agents: string[];
};

export async function uninstall(options: Options): Promise<string[]> {
  const removed: string[] = [];
  for (const agent of options.agents) {
    let entries: string[];
    try {
      entries = await readdir(agent);
    } catch {
      continue;
    }
    for (const entry of entries) {
      const link = path.join(agent, entry);
      if (!(await lstat(link)).isSymbolicLink()) continue;
      if (inside(path.resolve(agent, await readlink(link)), options.state)) {
        await unlink(link);
        removed.push(link);
      }
    }
  }
  await rm(options.state, { recursive: true, force: true });
  const parent = path.dirname(options.state);
  await rm(options.app ?? path.join(parent, "WorkshopDaemon.app"), { recursive: true, force: true });
  await rm(path.join(parent, "install.json"), { force: true });
  if (options.bin) {
    for (const name of ["workshop", "workshopd", "lathe"]) await rm(path.join(options.bin, name), { force: true });
  }
  if (options.web) await rm(options.web, { recursive: true, force: true });
  return removed;
}

export async function main(): Promise<number> {
  const dir = state();
  const bin = path.join(homedir(), ".local", "bin");
  const app = path.join(path.dirname(dir), "WorkshopDaemon.app");
  const web = path.join(path.dirname(dir), "web");
  const removed = await uninstall({ state: dir, agents: agents(), bin, app, web });
  for (const link of removed) console.log(`  removed ${link}`);
  console.log(`uninstall: removed ${removed.length} link(s) and ${dir}`);
  return 0;
}
