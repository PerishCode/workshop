import { fileURLToPath } from "node:url";
import { compile } from "sass";
import { expect, it } from "vitest";
import { ATOMS, SYSTEMS, TONES, stylesheet } from "@/token/index";

const { css } = compile(fileURLToPath(stylesheet()));
const rules = [...css.matchAll(/([^{}]+)\{([^{}]+)\}/g)];
const pairs = [
  "ink/ground",
  "ink/surface",
  "muted/ground",
  "bright/panel",
  "ondeck/deck",
  "onaccent/accent",
  "warn/flush",
  "onok/ok",
  "ink/code",
  "ink/panel",
  "muted/surface",
  "muted/panel",
  "muted/deck",
  "accent/ground",
  "accent/surface",
  "accent/panel",
  "onwell/well",
  "wellmuted/well",
];

for (const key of ["ink", "muted", "accent", "ok", "warn", "danger"]) {
  for (const base of ["surface", "deck", "panel", "ground", "code"]) {
    pairs.push(key + "/" + base);
  }
}

function mix(color: string, surface: string, index: number) {
  const channel = (hex: string) => parseInt(hex.slice(index, index + 2), 16);
  return Math.round(channel(color) * 0.11 + channel(surface) * 0.89)
    .toString(16)
    .padStart(2, "0");
}

function tint(color: string, surface: string) {
  return "#" + [1, 3, 5].map((index) => mix(color, surface, index)).join("");
}

function luminance(color: string) {
  expect(color).toMatch(/^#[\da-f]{6}$/i);
  return [0.2126, 0.7152, 0.0722].reduce((sum, weight, i) => {
    const offset = 1 + i * 2;
    const channel = parseInt(color.slice(offset, offset + 2), 16) / 255;
    return sum + weight * (channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4);
  }, 0);
}

function verify(tone: string, system: string) {
  const selector = "[data-tone=" + tone + "][data-system=" + system + "]";
  const selectors = ["[data-system]", selector, "[data-system=" + system + "]"];
  const atoms = new Map<string, string>();
  expect(css).toContain(selector);
  expect(ATOMS).toContain("--seam");
  expect(ATOMS).toContain("--ring");
  for (const [, group, block] of rules) {
    const matched = group
      .trim()
      .split(/,\s*/)
      .some((item) => selectors.includes(item));
    if (!matched) continue;
    for (const [, name, value] of block.matchAll(/(--\w+):\s*([^;]+);/g)) atoms.set(name, value);
  }
  expect([...atoms.keys()].sort()).toEqual([...ATOMS].sort());
  for (const key of ["accent", "ok", "warn", "danger"]) {
    const color = atoms.get("--" + key)!;
    const background = tint(color, atoms.get("--surface")!);
    const a = luminance(color) + 0.05;
    const b = luminance(background) + 0.05;
    expect(Math.max(a, b) / Math.min(a, b), key + " tag").toBeGreaterThanOrEqual(4.5);
  }
  for (const key of ["--seam", "--edge", "--rim", "--welledge"]) {
    expect(atoms.get(key), key).toMatch(/^color-mix\(in srgb, var\(--(ink|onwell)\) \d+%, transparent\)$/);
  }
  expect(atoms.get("--ring")).toContain("var(--accent)");
  for (const pair of pairs) {
    const [a, b] = pair.split("/").map((key) => luminance(atoms.get("--" + key)!) + 0.05);
    expect(Math.max(a, b) / Math.min(a, b), pair).toBeGreaterThanOrEqual(4.5);
  }
}

for (const tone of TONES) {
  for (const system of SYSTEMS) {
    it(tone + " " + system, () => verify(tone, system));
  }
}
