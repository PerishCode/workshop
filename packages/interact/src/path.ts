import type { Property, Schema } from "./types";

const mask = "[REDACTED]";
const word = /^[A-Za-z0-9_-]+/;

export function parsepath(expr: string): string[] | null {
  if (typeof expr !== "string" || !expr.startsWith("$")) return null;
  const out: string[] = [];
  let i = 1;
  while (i < expr.length) {
    const mark = expr[i];
    if (mark === ".") {
      const hit = word.exec(expr.slice(i + 1));
      if (!hit) return null;
      out.push(hit[0]);
      i += 1 + hit[0].length;
    } else if (mark === "[") {
      const quote = expr[i + 1];
      if (quote !== "'" && quote !== '"') return null;
      const end = expr.indexOf(quote, i + 2);
      if (end < 0 || expr[end + 1] !== "]") return null;
      const name = expr.slice(i + 2, end);
      if (!word.test(name) || word.exec(name)?.[0] !== name) return null;
      out.push(name);
      i = end + 2;
    } else return null;
  }
  return out;
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function readpath(data: unknown, expr: string): unknown {
  const segments = parsepath(expr);
  if (!segments) return undefined;
  let cursor: unknown = data;
  for (const segment of segments) {
    if (!record(cursor) || !Object.hasOwn(cursor, segment)) return undefined;
    cursor = cursor[segment];
  }
  return cursor;
}

export function issecret(prop: Property): boolean {
  return prop.writeOnly === true || prop.format === "secret";
}

function collect(props: Record<string, Property>, base: string, inherited: boolean, out: string[]) {
  for (const [key, prop] of Object.entries(props)) {
    const path = base + "." + key;
    const secret = inherited || issecret(prop);
    if (secret) out.push(path);
    if (prop.properties) collect(prop.properties, path, secret, out);
  }
}

export function secretpaths(schema: Schema): string[] {
  const out: string[] = [];
  collect(schema.properties, "$", false, out);
  return out;
}

function redact(props: Record<string, Property>, data: Record<string, unknown>, inherited: boolean) {
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(data)) {
    const prop = props[key];
    const secret = inherited || (prop ? issecret(prop) : false);
    if (record(value)) out[key] = redact(prop?.properties ?? {}, value, secret);
    else out[key] = secret ? mask : structuredClone(value);
  }
  return out;
}

export function project(schema: Schema, payload: Record<string, unknown>): Record<string, unknown> {
  return redact(schema.properties, payload, false);
}

export function extract(schema: Schema, payload: Record<string, unknown>, expr?: string): unknown {
  const view = project(schema, payload);
  if (!expr) return view;
  return readpath(view, expr);
}
