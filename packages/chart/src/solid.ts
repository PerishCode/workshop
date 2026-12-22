type Rgba = [number, number, number, number];

const clear: Rgba = [0, 0, 0, 0];
const digits = /-?\d*\.?\d+/g;
const share = /\s(\d*\.?\d+)%$/;

function nums(text: string): number[] {
  return (text.match(digits) ?? []).map(Number);
}

function hex(clean: string): Rgba | null {
  const raw = clean.slice(1);
  const full = raw.length === 3 || raw.length === 4 ? [...raw].map((ch) => ch + ch).join("") : raw;
  if (full.length !== 6 && full.length !== 8) return null;
  const parts = [0, 2, 4, 6].map((at) => (at < full.length ? Number.parseInt(full.slice(at, at + 2), 16) : 255));
  if (parts.some((part) => !Number.isFinite(part))) return null;
  return [parts[0], parts[1], parts[2], parts[3] / 255];
}

function split(text: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let start = 0;
  for (let at = 0; at < text.length; at += 1) {
    if (text[at] === "(") depth += 1;
    if (text[at] === ")") depth -= 1;
    if (text[at] === "," && depth === 0) {
      out.push(text.slice(start, at).trim());
      start = at + 1;
    }
  }
  out.push(text.slice(start).trim());
  return out;
}

function inner(clean: string): string {
  return clean.slice(clean.indexOf("(") + 1, clean.lastIndexOf(")"));
}

function weights(first: number | null, second: number | null): [number, number] {
  const a = first ?? (second === null ? 50 : 100 - second);
  const b = second ?? 100 - a;
  const total = a + b;
  return total > 0 ? [a / total, b / total] : [0.5, 0.5];
}

function entry(text: string): [Rgba | null, number | null] {
  const hit = share.exec(text);
  if (!hit) return [parse(text), null];
  return [parse(text.slice(0, hit.index)), Number(hit[1])];
}

function mix(args: string[]): Rgba | null {
  if (args.length !== 3) return null;
  const [one, pone] = entry(args[1]);
  const [two, ptwo] = entry(args[2]);
  if (!one || !two) return null;
  const [wa, wb] = weights(pone, ptwo);
  const alpha = one[3] * wa + two[3] * wb;
  if (alpha <= 0) return clear;
  const channel = (at: number) => (one[at] * one[3] * wa + two[at] * two[3] * wb) / alpha;
  return [channel(0), channel(1), channel(2), alpha];
}

function parse(text: string): Rgba | null {
  const clean = text.trim().toLowerCase();
  if (clean === "transparent") return clear;
  if (clean.startsWith("#")) return hex(clean);
  if (clean.startsWith("color-mix(")) return mix(split(inner(clean)));
  if (clean.startsWith("color(")) {
    const parts = nums(inner(clean).replace(/^\s*[a-z-]+/, ""));
    if (parts.length < 3) return null;
    return [parts[0] * 255, parts[1] * 255, parts[2] * 255, parts[3] ?? 1];
  }
  if (clean.startsWith("rgb")) {
    const parts = nums(inner(clean));
    if (parts.length < 3) return null;
    return [parts[0], parts[1], parts[2], parts[3] ?? 1];
  }
  return null;
}

function paint(color: Rgba): string {
  return `rgb(${color
    .slice(0, 3)
    .map((part) => Math.round(Math.min(255, Math.max(0, part))))
    .join(", ")})`;
}

export function solid(value: string, backdrop: string): string {
  const color = parse(value);
  if (!color) return value;
  if (color[3] >= 1 && /^(rgb|#)/i.test(value.trim())) return value;
  const under = parse(backdrop) ?? [0, 0, 0, 1];
  const alpha = color[3];
  const blend = (at: number) => color[at] * alpha + under[at] * (1 - alpha);
  return paint([blend(0), blend(1), blend(2), 1]);
}
