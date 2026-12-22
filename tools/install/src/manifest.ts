import { createHash } from "node:crypto";
import { mkdir, readFile, rename, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import type { Mode } from "./codesign.js";

export type Entry = {
  source: string;
  installed: string;
  identity: string;
  adhoc: boolean;
  plist?: string;
};

export type Manifest = Record<string, Entry>;

export function manifestpath(state: string): string {
  return path.join(path.dirname(state), "install.json");
}

export async function digestfile(target: string): Promise<string | null> {
  try {
    const data = await readFile(target);
    return createHash("sha256").update(data).digest("hex");
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === "ENOENT") return null;
    throw error;
  }
}

export function digesttext(text: string): string {
  return createHash("sha256").update(text, "utf8").digest("hex");
}

export async function readmanifest(file: string): Promise<Manifest> {
  try {
    const raw = await readFile(file, "utf8");
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) return parsed as Manifest;
    return {};
  } catch {
    return {};
  }
}

export async function writemanifest(file: string, data: Manifest): Promise<void> {
  await mkdir(path.dirname(file), { recursive: true });
  const tmp = `${file}.tmp.${process.pid}`;
  try {
    await writeFile(tmp, `${JSON.stringify(data, null, 2)}\n`, { mode: 0o644 });
    await rename(tmp, file);
  } catch (error) {
    await rm(tmp, { force: true });
    throw error;
  }
}

export function canskip(
  entry: Entry | undefined,
  source: string,
  installed: string | null,
  mode: Mode,
  plist?: string,
): boolean {
  if (!entry || !installed) return false;
  if (entry.source !== source || entry.installed !== installed) return false;
  if (plist !== undefined && entry.plist !== plist) return false;
  if (!mode.active) return !entry.adhoc && entry.identity === "";
  if (entry.adhoc || mode.adhoc) return false;
  return entry.identity === mode.identity;
}
