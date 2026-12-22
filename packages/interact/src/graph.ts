import { issecret, parsepath, project } from "./path";
import type { Diagnostic, Fieldstate, Graph, Property, Schema } from "./types";
import { defaultpayload, evalwhen, validatepayload } from "./validate";

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function overlay(base: Record<string, unknown>, over: Record<string, unknown>): Record<string, unknown> {
  const out = { ...base };
  for (const [key, value] of Object.entries(over)) {
    const prior = out[key];
    out[key] = record(prior) && record(value) ? overlay(prior, value) : structuredClone(value);
  }
  return out;
}

function segments(path: string): string[] {
  if (path.startsWith("$")) return parsepath(path) ?? [];
  return path.split(".").filter(Boolean);
}

function fields(
  props: Record<string, Property>,
  required: string[] | undefined,
  data: Record<string, unknown>,
  root: Record<string, unknown>,
  base: string,
  errors: Diagnostic[],
  inherited: boolean,
): Fieldstate[] {
  return Object.entries(props).map(([key, property]) => {
    const path = base + "." + key;
    const secret = inherited || issecret(property);
    const value = data[key];
    const state: Fieldstate = {
      key,
      path,
      property,
      required: required?.includes(key) ?? false,
      visible: evalwhen(property["x-when"], root),
      secret,
      value,
      error: errors.find((item) => item.path === path)?.message,
    };
    if (property.properties) {
      const inner = record(value) ? value : {};
      state.children = fields(property.properties, property.required, inner, root, path, errors, secret);
    }
    return state;
  });
}

function visible(
  props: Record<string, Property>,
  data: Record<string, unknown>,
  root: Record<string, unknown>,
): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [key, prop] of Object.entries(props)) {
    const value = data[key];
    if (value === undefined || !evalwhen(prop["x-when"], root)) continue;
    out[key] = prop.properties && record(value) ? visible(prop.properties, value, root) : structuredClone(value);
  }
  return out;
}

export function creategraph(schema: Schema, initial?: Record<string, unknown>): Graph {
  const listeners = new Set<() => void>();
  const start = () => overlay(defaultpayload(schema) ?? {}, initial ?? {});
  let values = start();

  function notify() {
    for (const fn of [...listeners]) fn();
  }

  return {
    state() {
      const errors = validatepayload(schema, values);
      const def = defaultpayload(schema);
      return {
        fields: fields(schema.properties, schema.required, values, values, "$", errors, false),
        values: structuredClone(values),
        errors,
        valid: errors.length === 0,
        hasdefault: def !== undefined && validatepayload(schema, def).length === 0,
      };
    },
    set(path, value) {
      const keys = segments(path);
      if (!keys.length) return;
      const next = structuredClone(values);
      let cursor = next;
      for (const key of keys.slice(0, -1)) {
        if (!record(cursor[key])) cursor[key] = {};
        cursor = cursor[key] as Record<string, unknown>;
      }
      cursor[keys[keys.length - 1]] = value;
      values = next;
      notify();
    },
    reset() {
      values = start();
      notify();
    },
    redacted() {
      return project(schema, values);
    },
    payload() {
      return visible(schema.properties, values, values);
    },
    subscribe(fn) {
      listeners.add(fn);
      return () => {
        listeners.delete(fn);
      };
    },
  };
}
