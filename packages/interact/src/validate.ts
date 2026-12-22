import { parsepath, readpath } from "./path";
import type { Diagnostic, Property, Schema, Timeout, When } from "./types";

const kinds = ["boolean", "string", "number", "integer", "object"];
const limit = 6;

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function evalwhen(when: When | undefined, values: Record<string, unknown>): boolean {
  if (!when) return true;
  const actual = readpath(values, when.path);
  if ("eq" in when && actual !== when.eq) return false;
  if ("ne" in when && actual === when.ne) return false;
  if (Array.isArray(when.in) && !when.in.includes(actual)) return false;
  return true;
}

function whencheck(when: unknown, path: string, out: Diagnostic[]) {
  if (!record(when)) {
    out.push({ path, message: "x-when must be an object" });
    return;
  }
  const keys = Object.keys(when);
  const extra = keys.filter((key) => !["path", "eq", "ne", "in"].includes(key));
  if (extra.length) out.push({ path, message: "x-when has unsupported keys: " + extra.join(",") });
  const text = when.path;
  const form = typeof text === "string" && (text.startsWith("$.") || text.startsWith("$["));
  if (!form || !parsepath(text as string)) out.push({ path, message: "x-when path must be a simple $ path" });
  const ops = ["eq", "ne", "in"].filter((key) => key in when);
  if (!ops.length) out.push({ path, message: "x-when needs eq, ne or in" });
  if ("in" in when && !Array.isArray(when.in)) out.push({ path, message: "x-when in must be an array" });
}

function listcheck(list: unknown, name: string, path: string, out: Diagnostic[]) {
  if (list === undefined) return;
  if (!Array.isArray(list)) out.push({ path, message: name + " must be an array" });
  else if (list.length > limit) out.push({ path, message: name + " exceeds " + limit + " items" });
}

function propcheck(prop: unknown, path: string, depth: number, out: Diagnostic[]): number {
  if (!record(prop)) {
    out.push({ path, message: "property must be an object" });
    return 0;
  }
  if (typeof prop.type !== "string" || !kinds.includes(prop.type)) {
    out.push({ path, message: "unsupported type" });
    return 0;
  }
  listcheck(prop.enum, "enum", path, out);
  listcheck(prop.oneOf, "oneOf", path, out);
  if ("x-when" in prop) whencheck(prop["x-when"], path, out);
  if (prop.type !== "object") return 1;
  if (depth >= 2) {
    out.push({ path, message: "nesting deeper than 2 levels" });
    return 0;
  }
  return groupcheck(prop.properties, path, depth + 1, out);
}

function groupcheck(props: unknown, path: string, depth: number, out: Diagnostic[]): number {
  if (!record(props)) {
    out.push({ path, message: "object requires properties" });
    return 0;
  }
  const keys = Object.keys(props);
  if (keys.length > limit) out.push({ path, message: "more than " + limit + " properties" });
  let leaves = 0;
  for (const key of keys) leaves += propcheck(props[key], path + "." + key, depth, out);
  return leaves;
}

export function validateschema(schema: unknown, ontimeout?: Timeout): Diagnostic[] {
  const out: Diagnostic[] = [];
  if (!record(schema) || schema.type !== "object") {
    return [{ path: "$", message: "root must be an object schema" }];
  }
  const leaves = groupcheck(schema.properties, "$", 1, out);
  if (leaves > limit) out.push({ path: "$", message: "more than " + limit + " leaf properties" });
  if (out.length) return out;
  if (ontimeout === "adopt_default") {
    const def = defaultpayload(schema as Schema);
    if (!def) out.push({ path: "$", message: "adopt_default requires a default" });
    else out.push(...validatepayload(schema as Schema, def));
  }
  return out;
}

function merge(base: Record<string, unknown>, over: Record<string, unknown>): Record<string, unknown> {
  const out = { ...base };
  for (const [key, value] of Object.entries(over)) {
    const prior = out[key];
    out[key] = record(prior) && record(value) ? merge(prior, value) : structuredClone(value);
  }
  return out;
}

function collect(props: Record<string, Property>): Record<string, unknown> {
  let out: Record<string, unknown> = {};
  for (const [key, prop] of Object.entries(props)) {
    const nested = prop.properties ? collect(prop.properties) : {};
    const own = record(prop.default) ? prop.default : {};
    const merged = merge(nested, own);
    if (prop.type === "object") {
      if (Object.keys(merged).length) out[key] = merged;
    } else if (prop.default !== undefined) out = { ...out, [key]: structuredClone(prop.default) };
  }
  return out;
}

export function defaultpayload(schema: Schema): Record<string, unknown> | undefined {
  const result = merge(collect(schema.properties), schema.default ?? {});
  return Object.keys(result).length ? result : undefined;
}

function missing(value: unknown): boolean {
  return value === undefined || value === null || value === "";
}

function typecheck(prop: Property, value: unknown): string | undefined {
  if (prop.type === "boolean" && typeof value !== "boolean") return "must be a boolean";
  if (prop.type === "string" && typeof value !== "string") return "must be a string";
  if (prop.type === "number" && (typeof value !== "number" || !Number.isFinite(value))) return "must be a number";
  if (prop.type === "integer" && !Number.isInteger(value)) return "must be an integer";
  return undefined;
}

function rangecheck(prop: Property, value: unknown): string | undefined {
  if (typeof value === "string" && prop.maxLength !== undefined && value.length > prop.maxLength) {
    return "must be at most " + prop.maxLength + " characters";
  }
  if (typeof value !== "number") return undefined;
  if (prop.minimum !== undefined && value < prop.minimum) return "must be at least " + prop.minimum;
  if (prop.maximum !== undefined && value > prop.maximum) return "must be at most " + prop.maximum;
  if (prop.multipleOf) {
    const ratio = value / prop.multipleOf;
    if (Math.abs(ratio - Math.round(ratio)) > 1e-9) return "must be a multiple of " + prop.multipleOf;
  }
  return undefined;
}

function choicecheck(prop: Property, value: unknown): string | undefined {
  if (prop.enum && !prop.enum.includes(value as string)) return "must be one of the allowed values";
  if (prop.oneOf && !prop.oneOf.some((choice) => choice.const === value)) return "must be one of the options";
  return undefined;
}

function valuecheck(prop: Property, path: string, value: unknown, out: Diagnostic[]) {
  const message = typecheck(prop, value) ?? rangecheck(prop, value) ?? choicecheck(prop, value);
  if (message) out.push({ path, message });
}

function walk(
  props: Record<string, Property>,
  required: string[] | undefined,
  data: Record<string, unknown>,
  root: Record<string, unknown>,
  base: string,
  out: Diagnostic[],
) {
  for (const [key, prop] of Object.entries(props)) {
    if (!evalwhen(prop["x-when"], root)) continue;
    const path = base + "." + key;
    const value = data[key];
    if (missing(value)) {
      if (required?.includes(key)) out.push({ path, message: "is required" });
    } else if (prop.type === "object") {
      if (record(value)) walk(prop.properties ?? {}, prop.required, value, root, path, out);
      else out.push({ path, message: "must be an object" });
    } else valuecheck(prop, path, value, out);
  }
}

export function validatepayload(schema: Schema, payload: unknown): Diagnostic[] {
  if (!record(payload)) return [{ path: "$", message: "payload must be an object" }];
  const out: Diagnostic[] = [];
  walk(schema.properties, schema.required, payload, payload, "$", out);
  return out;
}
