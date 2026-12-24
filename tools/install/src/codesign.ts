import { randomBytes } from "node:crypto";
import { spawnSync } from "node:child_process";
import { chmod, mkdtemp, rm, writeFile } from "node:fs/promises";
import { homedir, tmpdir } from "node:os";
import path from "node:path";

export const certname = "Workshop Local Signer";

const identifiers: Record<string, string> = {
  workshopd: "work.perish.workshopd",
  workshop: "work.perish.workshop",
  lathe: "work.perish.lathe",
  "WorkshopDaemon.app": "work.perish.workshopd",
  "Workshop.app": "work.perish.workshop.app",
};

const untrustedhint =
  'codesign: "Workshop Local Signer" exists in login keychain but is not trusted; run "workshop setup --codesign-only" (or "workshop setup") and re-run install, or set WORKSHOP_CODESIGN_IDENTITY';

const adhochint =
  'codesign: using ad-hoc signature; run "workshop setup --codesign-only" (or "workshop setup") to install and trust "Workshop Local Signer", or set WORKSHOP_CODESIGN_IDENTITY to persist macOS TCC permissions across upgrades';

export type Command = {
  status: number | null;
  stdout: string;
  stderr: string;
};

export type Runner = (command: string, args: string[]) => Command;

export type Deps = {
  platform?: NodeJS.Platform;
  env?: NodeJS.ProcessEnv;
  home?: string;
  run?: Runner;
  warn?: (message: string) => void;
};

export type Signed = {
  binary: string;
  identifier: string;
  identity: string;
  adhoc: boolean;
  skipped: boolean;
};

export type Signer = (binaries: string[]) => Promise<Signed[]>;

type Identity = {
  hash: string;
  name: string;
};

export type Resolved = {
  identity: string;
  hash?: string;
  adhoc: boolean;
  hint?: string;
};

export type Mode = {
  active: boolean;
  identity: string;
  hash?: string;
  adhoc: boolean;
};

function issha1(value: string): boolean {
  return /^[0-9A-Fa-f]{40}$/.test(value);
}

export function bundleid(binary: string): string {
  const name = path.basename(binary);
  return identifiers[name] ?? `work.perish.${name}`;
}

export function requirement(id: string, resolved: Pick<Resolved, "adhoc" | "hash">): string | null {
  if (resolved.adhoc) return null;
  if (resolved.hash)
    return `=designated => identifier "${id}" and certificate leaf = H"${resolved.hash.toLowerCase()}"`;
  return `=designated => identifier "${id}" and anchor trusted`;
}

function parseidentities(output: string, validonly = true): Identity[] {
  const pattern = validonly
    ? /^\s*\d+\)\s+([0-9A-Fa-f]{40})\s+"([^"]+)"\s*$/
    : /^\s*\d+\)\s+([0-9A-Fa-f]{40})\s+"([^"]+)"/;
  const list: Identity[] = [];
  for (const line of output.split(/\r?\n/)) {
    const match = line.match(pattern);
    if (match) list.push({ hash: match[1], name: match[2] });
  }
  return list;
}

function isapple(name: string): boolean {
  return (
    name === "Apple Development" ||
    name.startsWith("Apple Development:") ||
    name === "Developer ID Application" ||
    name.startsWith("Developer ID Application:")
  );
}

export function parseidentity(output: string, name = certname, validonly = true): string | null {
  const found = parseidentities(output, validonly).find((item) => item.name === name);
  return found ? found.hash : null;
}

export function pickidentity(output: string): string | null {
  const valid = parseidentities(output, true);
  const apple = valid.find((item) => isapple(item.name));
  if (apple) return apple.hash;
  const local = valid.find((item) => item.name === certname);
  return local ? local.hash : null;
}

export function defaultrun(command: string, args: string[]): Command {
  const result = spawnSync(command, args, { encoding: "utf8" });
  return {
    status: result.status,
    stdout: result.stdout ?? "",
    stderr: result.stderr ?? "",
  };
}

export function verifysignature(run: Runner, target: string, expectedid: string): boolean {
  const verified = run("/usr/bin/codesign", ["--verify", "--strict", target]);
  if (verified.status !== 0) return false;
  const info = run("/usr/bin/codesign", ["-dv", target]);
  if (info.status !== 0) return false;
  const combined = `${info.stdout}\n${info.stderr}`;
  return combined.split(/\r?\n/).some((line) => line.trim() === `Identifier=${expectedid}`);
}

export function registerapp(target: string, deps: Deps = {}): boolean {
  const run = deps.run ?? defaultrun;
  const result = run(
    "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister",
    ["-f", target],
  );
  if (result.status !== 0) (deps.warn ?? console.warn)(`LaunchServices registration failed for ${target}`);
  return result.status === 0;
}

function certconfig(name: string): string {
  return [
    "[req]",
    "distinguished_name = dn",
    "x509_extensions = ext",
    "prompt = no",
    "[dn]",
    `CN = ${name}`,
    "[ext]",
    "basicConstraints = critical,CA:FALSE",
    "keyUsage = critical,digitalSignature",
    "extendedKeyUsage = critical,codeSigning",
    "",
  ].join("\n");
}

function findvalid(run: Runner): string | null {
  const result = run("/usr/bin/security", ["find-identity", "-v", "-p", "codesigning"]);
  if (result.status !== 0) return null;
  return pickidentity(result.stdout);
}

function findnamed(run: Runner, validonly: boolean, keychain?: string, name = certname): string | null {
  const args = validonly ? ["find-identity", "-v", "-p", "codesigning"] : ["find-identity", "-p", "codesigning"];
  if (keychain) args.push(keychain);
  const result = run("/usr/bin/security", args);
  if (result.status !== 0) return null;
  return parseidentity(result.stdout, name, validonly);
}

async function createcert(run: Runner, keychain: string): Promise<string | null> {
  if (findnamed(run, false, keychain)) return null;
  const dir = await mkdtemp(path.join(tmpdir(), "workshop-codesign-"));
  try {
    await chmod(dir, 0o700);
    const cnf = path.join(dir, "cert.cnf");
    const key = path.join(dir, "key.pem");
    const cert = path.join(dir, "cert.pem");
    const p12 = path.join(dir, "cert.p12");
    const pass = randomBytes(24).toString("hex");
    await writeFile(cnf, certconfig(certname), { mode: 0o600 });
    const req = run("/usr/bin/openssl", [
      "req",
      "-x509",
      "-newkey",
      "rsa:2048",
      "-nodes",
      "-keyout",
      key,
      "-out",
      cert,
      "-days",
      "3650",
      "-config",
      cnf,
      "-sha256",
    ]);
    if (req.status !== 0) return null;
    const exp = run("/usr/bin/openssl", [
      "pkcs12",
      "-export",
      "-inkey",
      key,
      "-in",
      cert,
      "-out",
      p12,
      "-passout",
      `pass:${pass}`,
    ]);
    if (exp.status !== 0) return null;
    const imp = run("/usr/bin/security", ["import", p12, "-k", keychain, "-P", pass, "-T", "/usr/bin/codesign"]);
    if (imp.status !== 0) return null;
    return findnamed(run, true);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

export function signmode(deps: Deps = {}): Mode {
  const platform = deps.platform ?? process.platform;
  if (platform !== "darwin") return { active: false, identity: "", adhoc: false };
  const run = deps.run ?? defaultrun;
  const env = deps.env ?? process.env;
  const explicit = env.WORKSHOP_CODESIGN_IDENTITY?.trim();
  if (explicit) {
    const hash = issha1(explicit) ? explicit.toLowerCase() : findnamed(run, true, undefined, explicit)?.toLowerCase();
    return { active: true, identity: explicit, hash, adhoc: false };
  }
  const existing = findvalid(run);
  if (existing) return { active: true, identity: existing, hash: existing.toLowerCase(), adhoc: false };
  return { active: true, identity: "-", adhoc: true };
}

export async function resolveidentity(run: Runner, env: NodeJS.ProcessEnv, home: string): Promise<Resolved> {
  const explicit = env.WORKSHOP_CODESIGN_IDENTITY?.trim();
  if (explicit) {
    const hash = issha1(explicit) ? explicit.toLowerCase() : findnamed(run, true, undefined, explicit)?.toLowerCase();
    return { identity: explicit, hash, adhoc: false };
  }
  const existing = findvalid(run);
  if (existing) return { identity: existing, hash: existing.toLowerCase(), adhoc: false };
  if (findnamed(run, false)) return { identity: "-", adhoc: true, hint: untrustedhint };
  const skip = env.WORKSHOP_SKIP_CODESIGN === "1" || Boolean(env.CI);
  if (!skip) {
    const keychain = path.join(home, "Library", "Keychains", "login.keychain-db");
    const created = await createcert(run, keychain);
    if (created) return { identity: created, hash: created.toLowerCase(), adhoc: false };
    if (findnamed(run, false, keychain)) return { identity: "-", adhoc: true, hint: untrustedhint };
  }
  return { identity: "-", adhoc: true, hint: adhochint };
}

function signbinary(run: Runner, binary: string, id: string, identity: string, req: string | null): boolean {
  const args = ["--force", "--sign", identity, "--identifier", id];
  if (req) args.push("--requirements", req);
  args.push(binary);
  const result = run("/usr/bin/codesign", args);
  return result.status === 0;
}

export async function codesign(binaries: string[], deps: Deps = {}): Promise<Signed[]> {
  if (binaries.length === 0) return [];
  const platform = deps.platform ?? process.platform;
  if (platform !== "darwin") {
    return binaries.map((binary) => ({
      binary,
      identifier: bundleid(binary),
      identity: "",
      adhoc: false,
      skipped: true,
    }));
  }
  const run = deps.run ?? defaultrun;
  const env = deps.env ?? process.env;
  const home = deps.home ?? homedir();
  const warn = deps.warn ?? ((message: string) => console.warn(message));
  const resolved = await resolveidentity(run, env, home);
  let warned = false;
  const notify = (message: string) => {
    if (warned) return;
    warned = true;
    warn(message);
  };
  if (resolved.hint) notify(resolved.hint);
  const results: Signed[] = [];
  for (const binary of binaries) {
    const id = bundleid(binary);
    const req = requirement(id, resolved);
    if (signbinary(run, binary, id, resolved.identity, req)) {
      results.push({ binary, identifier: id, identity: resolved.identity, adhoc: resolved.adhoc, skipped: false });
      continue;
    }
    if (!resolved.adhoc) {
      signbinary(run, binary, id, "-", null);
      notify(adhochint);
      results.push({ binary, identifier: id, identity: "-", adhoc: true, skipped: false });
      continue;
    }
    results.push({ binary, identifier: id, identity: "-", adhoc: true, skipped: true });
  }
  return results;
}
