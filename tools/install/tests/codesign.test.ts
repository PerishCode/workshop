import { access } from "node:fs/promises";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  bundleid,
  certname,
  codesign,
  parseidentity,
  pickidentity,
  requirement,
  registerapp,
  signmode,
  verifysignature,
  type Command,
  type Runner,
} from "@/codesign";

type Call = { command: string; args: string[] };

const ok = (stdout = "", stderr = ""): Command => ({ status: 0, stdout, stderr });
const fail = (stderr = "failed"): Command => ({ status: 1, stdout: "", stderr });

const samplehash = "4D3288287E10147E78FE145B767021673D881118";
const applehash = "1111222233334444555566667777888899990000";
const devidhash = "AAAABBBBCCCCDDDDEEEEFFFF0000111122223333";
const binaries = ["/tmp/staging/workshopd", "/tmp/staging/workshop"];

const leafreq = (id: string, hash: string) =>
  `=designated => identifier "${id}" and certificate leaf = H"${hash.toLowerCase()}"`;
const anchorreq = (id: string) => `=designated => identifier "${id}" and anchor trusted`;

const signcall = (identity: string, id: string, binary: string, req?: string): Call => ({
  command: "/usr/bin/codesign",
  args: req
    ? ["--force", "--sign", identity, "--identifier", id, "--requirements", req, binary]
    : ["--force", "--sign", identity, "--identifier", id, binary],
});

describe("codesign", () => {
  it("maps stable deterministic identifiers for binaries and app bundle", () => {
    expect(certname).toBe("Workshop Local Signer");
    expect(bundleid("/Users/test/.local/bin/workshopd")).toBe("work.perish.workshopd");
    expect(bundleid("/Users/test/.local/bin/workshop")).toBe("work.perish.workshop");
    expect(bundleid("/Users/test/.local/state/workshop/WorkshopDaemon.app")).toBe("work.perish.workshopd");
    expect(bundleid("/Users/x/Applications/Workshop.app")).toBe("work.perish.workshop.app");
    expect(requirement("work.perish.workshopd", { adhoc: true })).toBeNull();
    expect(requirement("work.perish.workshopd", { adhoc: false, hash: samplehash })).toBe(
      leafreq("work.perish.workshopd", samplehash),
    );
    expect(requirement("work.perish.workshopd", { adhoc: false })).toBe(anchorreq("work.perish.workshopd"));
  });

  it("registers apps with LaunchServices without failing on errors", () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const runner: Runner = (command, args) => (calls.push({ command, args }), ok());
    expect(registerapp("/tmp/Workshop.app", { run: runner })).toBe(true);
    expect(calls[0].args).toEqual(["-f", "/tmp/Workshop.app"]);
    expect(registerapp("/tmp/Workshop.app", { run: () => fail(), warn: (message) => warnings.push(message) })).toBe(
      false,
    );
    expect(warnings).toHaveLength(1);
  });

  it("parses valid and untrusted security find-identity output cleanly", () => {
    const valid = `  1) ${samplehash} "${certname}"\n     1 valid identities found\n`;
    const untrusted = `  1) ${samplehash} "${certname}" (CSSMERR_TP_NOT_TRUSTED)\n     1 identities found\n`;
    expect(parseidentity(valid, certname, true)).toBe(samplehash);
    expect(parseidentity(untrusted, certname, true)).toBeNull();
    expect(parseidentity(untrusted, certname, false)).toBe(samplehash);
  });

  it("prefers valid Apple Development or Developer ID Application over Workshop Local Signer", () => {
    const mixed = [
      `  1) ${samplehash} "${certname}"`,
      `  2) ${applehash} "Apple Development: Alice (TEAMID)"`,
      "     2 valid identities found",
    ].join("\n");
    const devid = [
      `  1) ${samplehash} "${certname}"`,
      `  2) ${devidhash} "Developer ID Application: Acme Corp (TEAMID)"`,
      "     2 valid identities found",
    ].join("\n");
    const revokedapple = [
      `  1) ${applehash} "Apple Development: Alice (TEAMID)" (CSSMERR_TP_CERT_REVOKED)`,
      `  2) ${samplehash} "${certname}"`,
    ].join("\n");
    expect(pickidentity(mixed)).toBe(applehash);
    expect(pickidentity(devid)).toBe(devidhash);
    expect(pickidentity(revokedapple)).toBe(samplehash);
  });

  it("skips signing on non-darwin platforms without running external commands", async () => {
    const calls: Call[] = [];
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      return ok();
    };
    const results = await codesign(binaries, { platform: "linux", run });
    expect(calls).toHaveLength(0);
    expect(results).toEqual([
      { binary: binaries[0], identifier: "work.perish.workshopd", identity: "", adhoc: false, skipped: true },
      { binary: binaries[1], identifier: "work.perish.workshop", identity: "", adhoc: false, skipped: true },
    ]);
    expect(signmode({ platform: "linux", run })).toEqual({ active: false, identity: "", adhoc: false });
  });

  it("uses WORKSHOP_CODESIGN_IDENTITY override with resolved SHA-1 DR or anchor trusted fallback", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/security") return ok(`  1) ${applehash} "Apple Development: Alice (TEAMID)"\n`);
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: { WORKSHOP_CODESIGN_IDENTITY: "Apple Development: Alice (TEAMID)" },
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(warnings).toHaveLength(0);
    expect(calls).toEqual([
      { command: "/usr/bin/security", args: ["find-identity", "-v", "-p", "codesigning"] },
      signcall(
        "Apple Development: Alice (TEAMID)",
        "work.perish.workshopd",
        binaries[0],
        leafreq("work.perish.workshopd", applehash),
      ),
      signcall(
        "Apple Development: Alice (TEAMID)",
        "work.perish.workshop",
        binaries[1],
        leafreq("work.perish.workshop", applehash),
      ),
    ]);
    expect(results.every((item) => !item.adhoc && !item.skipped)).toBe(true);

    const fallbackcalls: Call[] = [];
    await codesign([binaries[0]], {
      platform: "darwin",
      env: { WORKSHOP_CODESIGN_IDENTITY: "Custom Named Cert" },
      run: (command, args) => {
        fallbackcalls.push({ command, args });
        if (command === "/usr/bin/security") return ok("     0 valid identities found\n");
        return ok();
      },
      warn: (msg) => warnings.push(msg),
    });
    expect(fallbackcalls[1]).toEqual(
      signcall("Custom Named Cert", "work.perish.workshopd", binaries[0], anchorreq("work.perish.workshopd")),
    );
  });

  it("uses existing valid Apple Development or Developer ID Application with leaf DR", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const output = [
      `  1) ${samplehash} "${certname}"`,
      `  2) ${devidhash} "Developer ID Application: Acme Corp (TEAMID)"`,
    ].join("\n");
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/security") return ok(output);
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: {},
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(warnings).toHaveLength(0);
    expect(calls).toEqual([
      { command: "/usr/bin/security", args: ["find-identity", "-v", "-p", "codesigning"] },
      signcall(devidhash, "work.perish.workshopd", binaries[0], leafreq("work.perish.workshopd", devidhash)),
      signcall(devidhash, "work.perish.workshop", binaries[1], leafreq("work.perish.workshop", devidhash)),
    ]);
    expect(results.map((item) => item.identity)).toEqual([devidhash, devidhash]);
  });

  it("reuses an existing valid Workshop Local Signer identity with leaf DR", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/security") return ok(`  1) ${samplehash} "${certname}"\n`);
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: {},
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(warnings).toHaveLength(0);
    expect(calls).toEqual([
      { command: "/usr/bin/security", args: ["find-identity", "-v", "-p", "codesigning"] },
      signcall(samplehash, "work.perish.workshopd", binaries[0], leafreq("work.perish.workshopd", samplehash)),
      signcall(samplehash, "work.perish.workshop", binaries[1], leafreq("work.perish.workshop", samplehash)),
    ]);
    expect(results.map((item) => item.identity)).toEqual([samplehash, samplehash]);
  });

  it("creates and imports Workshop Local Signer once into login keychain and cleans temp files", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    let imported = false;
    let tempdir = "";
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/openssl" && args[0] === "req") {
        const keyindex = args.indexOf("-keyout");
        tempdir = path.dirname(args[keyindex + 1]);
        return ok();
      }
      if (command === "/usr/bin/security" && args[0] === "import") {
        imported = true;
        return ok();
      }
      if (command === "/usr/bin/security" && args[0] === "find-identity") {
        return ok(imported ? `  1) ${samplehash} "${certname}"\n` : "     0 valid identities found\n");
      }
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: {},
      home: "/Users/mock",
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(warnings).toHaveLength(0);
    expect(results.map((item) => item.identity)).toEqual([samplehash, samplehash]);
    const imp = calls.find((item) => item.command === "/usr/bin/security" && item.args[0] === "import");
    expect(imp?.args).toContain("/Users/mock/Library/Keychains/login.keychain-db");
    expect(imp?.args).toContain("-T");
    expect(imp?.args).toContain("/usr/bin/codesign");
    expect(tempdir).toBeTruthy();
    await expect(access(tempdir)).rejects.toThrow();
  });

  it("does not duplicate an untrusted cert and points to workshop setup --codesign-only", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/security" && args.includes("-v")) return ok("     0 valid identities found\n");
      if (command === "/usr/bin/security") return ok(`  1) ${samplehash} "${certname}" (CSSMERR_TP_NOT_TRUSTED)\n`);
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: {},
      home: "/Users/mock",
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(calls.some((item) => item.command === "/usr/bin/openssl")).toBe(false);
    expect(calls.some((item) => item.args[0] === "import")).toBe(false);
    expect(warnings).toHaveLength(1);
    expect(warnings[0]).toContain("Workshop Local Signer");
    expect(warnings[0]).toContain("workshop setup --codesign-only");
    expect(warnings[0]).toContain("WORKSHOP_CODESIGN_IDENTITY");
    expect(results).toEqual([
      { binary: binaries[0], identifier: "work.perish.workshopd", identity: "-", adhoc: true, skipped: false },
      { binary: binaries[1], identifier: "work.perish.workshop", identity: "-", adhoc: true, skipped: false },
    ]);
  });

  it("skips cert creation when WORKSHOP_SKIP_CODESIGN=1 and falls back safely to ad-hoc", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/security") return ok("     0 valid identities found\n");
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: { WORKSHOP_SKIP_CODESIGN: "1" },
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(calls.some((item) => item.command === "/usr/bin/openssl")).toBe(false);
    expect(warnings).toHaveLength(1);
    expect(warnings[0]).toContain("WORKSHOP_CODESIGN_IDENTITY");
    expect(results.every((item) => item.adhoc && !item.skipped)).toBe(true);
  });

  it("falls back to ad-hoc signing with guidance when keychain signing fails", async () => {
    const calls: Call[] = [];
    const warnings: string[] = [];
    const run: Runner = (command, args) => {
      calls.push({ command, args });
      if (command === "/usr/bin/codesign" && args[2] !== "-") return fail("errSecInteractionNotAllowed");
      return ok();
    };
    const results = await codesign(binaries, {
      platform: "darwin",
      env: { WORKSHOP_CODESIGN_IDENTITY: "Locked Cert" },
      run,
      warn: (msg) => warnings.push(msg),
    });
    expect(warnings).toHaveLength(1);
    expect(warnings[0]).toContain("WORKSHOP_CODESIGN_IDENTITY");
    expect(results).toEqual([
      { binary: binaries[0], identifier: "work.perish.workshopd", identity: "-", adhoc: true, skipped: false },
      { binary: binaries[1], identifier: "work.perish.workshop", identity: "-", adhoc: true, skipped: false },
    ]);
    expect(
      calls.filter((item) => item.command === "/usr/bin/codesign" && item.args[2] === "-").map((item) => item.args[4]),
    ).toEqual(["work.perish.workshopd", "work.perish.workshop"]);
  });

  it("verifies signature validity and exact identifier match", () => {
    const good: Runner = (cmd, args) => {
      if (cmd && args[0] === "--verify") return ok();
      return ok("", "Executable=/tmp/workshopd\nIdentifier=work.perish.workshopd\n");
    };
    const wrongid: Runner = (cmd, args) => {
      if (cmd && args[0] === "--verify") return ok();
      return ok("", "Identifier=work.perish.other\n");
    };
    const invalid: Runner = (cmd, args) => (cmd && args[0] === "--verify" ? fail("invalid") : ok());
    expect(verifysignature(good, "/tmp/workshopd", "work.perish.workshopd")).toBe(true);
    expect(verifysignature(wrongid, "/tmp/workshopd", "work.perish.workshopd")).toBe(false);
    expect(verifysignature(invalid, "/tmp/workshopd", "work.perish.workshopd")).toBe(false);
  });
});
