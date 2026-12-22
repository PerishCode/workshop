import { icons, signs, tagsign, type Sign } from "@/index";
import { expect, it } from "vitest";

const required: Sign[] = [
  "gemini",
  "agy",
  "codex",
  "pi",
  "feishu",
  "channel",
  "operator",
  "leader",
  "secretary",
  "deputy",
  "worker",
  "system",
  "board",
  "task",
  "timer",
  "decision",
  "running",
  "idle",
  "quota",
  "alert",
  "confirm",
  "check",
  "list",
  "folder",
  "anchor",
  "hourglass",
  "feather",
  "radar",
  "compass",
  "database",
  "server",
  "anvil",
];

it("provides Lucide-style multi-primitive geometry for brand, channel and semantic icons", () => {
  for (const name of required) {
    const nodes = signs[name];
    expect(nodes, name).toBeDefined();
    expect(nodes.length, name).toBeGreaterThan(0);
    expect(icons[name], name).toBe(nodes);
  }
  expect(signs.gemini).toEqual(signs.agy);
  expect(signs.feishu).toEqual(signs.channel);
  expect(signs.codex.length).toBeGreaterThanOrEqual(2);
  expect(signs.pi.length).toBeGreaterThanOrEqual(3);
  expect(signs.operator.some((node) => node.type === "circle")).toBe(true);
  expect(signs.worker.some((node) => node.type === "circle")).toBe(true);
  expect(signs.timer.some((node) => node.type === "circle")).toBe(true);
  expect(signs.decision.some((node) => node.type === "circle")).toBe(true);
  expect(signs.anchor.length).toBeGreaterThanOrEqual(4);
  expect(signs.hourglass.length).toBeGreaterThanOrEqual(4);
  expect(signs.feather.length).toBeGreaterThanOrEqual(2);
  expect(signs.radar.length).toBeGreaterThanOrEqual(4);
  expect(signs.compass.length).toBeGreaterThanOrEqual(2);
  expect(signs.database.length).toBeGreaterThanOrEqual(3);
  expect(signs.server.length).toBeGreaterThanOrEqual(4);
  expect(signs.anvil.length).toBeGreaterThanOrEqual(3);
  expect(signs.deputy.length).toBeGreaterThanOrEqual(3);
});

it("maps builtin group labels and agent tags deterministically to semantic icons", () => {
  const cases: [string, Sign | null][] = [
    ["resident", "anchor"],
    ["RESIDENT", "anchor"],
    ["ephemeral", "hourglass"],
    ["core-business", "shield"],
    ["routing:light-canary", "feather"],
    ["inspect:auto", "radar"],
    ["leader", "leader"],
    ["system:leader", "leader"],
    ["worker", "worker"],
    ["system:worker", "worker"],
    ["secretary", "secretary"],
    ["scout", "feather"],
    ["secretary:deputy", "deputy"],
    ["secretary:patrol", "heartbeat"],
    ["secretary:hygiene", "heartbeat"],
    ["secretary:feedback-triage", "feedback"],
    ["secretary:chief", "secretary"],
    ["secretary:intake", "secretary"],
    ["domain:platform", "anvil"],
    ["domain:warehouse", "database"],
    ["domain:infra", "server"],
    ["domain:delivery", "compass"],
    ["domain:od", "compass"],
    ["domain:od-cloud", "compass"],
    ["domain:efficiency", "timer"],
    ["inspector", "radar"],
    ["patrol", "heartbeat"],
    ["hygiene", "heartbeat"],
    ["ops:patrol", "heartbeat"],
    ["repo:hygiene", "heartbeat"],
    ["cli-audit", "terminal"],
    ["verifier", null],
    ["custom:alpha", null],
    ["", null],
  ];
  for (const [tag, expected] of cases) {
    expect(tagsign(tag), tag).toBe(expected);
  }
});
