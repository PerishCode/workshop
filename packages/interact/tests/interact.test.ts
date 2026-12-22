import { expect, it } from "vitest";
import {
  creategraph,
  defaultpayload,
  evalwhen,
  extract,
  parsepath,
  project,
  readpath,
  secretpaths,
  validatepayload,
  validateschema,
} from "@/index";
import type { Schema } from "@/index";

const schema: Schema = {
  type: "object",
  required: ["mode"],
  properties: {
    mode: {
      type: "string",
      oneOf: [
        { const: "a", title: "A" },
        { const: "b", title: "B" },
      ],
      default: "a",
    },
    token: { type: "string", writeOnly: true, "x-when": { path: "$.mode", eq: "b" } },
    retries: { type: "integer", minimum: 1, maximum: 5, default: 2 },
    auth: {
      type: "object",
      properties: { user: { type: "string", maxLength: 4 }, pass: { type: "string", format: "secret" } },
    },
  },
};

it("parses simple paths and rejects expressions", () => {
  expect(parsepath("$.a.b")).toEqual(["a", "b"]);
  expect(parsepath("$['a'][\"b\"]")).toEqual(["a", "b"]);
  expect(parsepath("$.a['b']")).toEqual(["a", "b"]);
  expect(parsepath("$.*")).toBeNull();
  expect(parsepath("$..a")).toBeNull();
  expect(parsepath("$[?(@.a)]")).toBeNull();
  expect(parsepath("a.b")).toBeNull();
  expect(readpath({ a: { b: 1 } }, "$.a.b")).toBe(1);
  expect(readpath({ a: 1 }, "$.x")).toBeUndefined();
});

it("evaluates declarative predicates", () => {
  const values = { m: "x" };
  expect(evalwhen(undefined, values)).toBe(true);
  expect(evalwhen({ path: "$.m", eq: "x" }, values)).toBe(true);
  expect(evalwhen({ path: "$.m", ne: "x" }, values)).toBe(false);
  expect(evalwhen({ path: "$.m", in: ["y", "x"] }, values)).toBe(true);
  expect(evalwhen({ path: "$.m", in: ["y"] }, values)).toBe(false);
});

it("accepts a valid schema and enforces anti-bloat limits", () => {
  expect(validateschema(schema)).toEqual([]);
  expect(validateschema({ type: "string" })).toHaveLength(1);
  const deep = {
    type: "object",
    properties: { a: { type: "object", properties: { b: { type: "object", properties: {} } } } },
  };
  expect(validateschema(deep).length).toBeGreaterThan(0);
  const wide = {
    type: "object",
    properties: Object.fromEntries("abcdefg".split("").map((k) => [k, { type: "string" }])),
  };
  expect(validateschema(wide).length).toBeGreaterThan(0);
  const many = { type: "object", properties: { a: { type: "string", enum: [1, 2, 3, 4, 5, 6, 7] } } };
  expect(validateschema(many).length).toBeGreaterThan(0);
  expect(validateschema({ type: "object", properties: { a: { type: "array" } } }).length).toBeGreaterThan(0);
});

it("validates x-when strictly", () => {
  const bad = (when: unknown) =>
    validateschema({ type: "object", properties: { a: { type: "string", "x-when": when } } }).length > 0;
  expect(bad("$.a == 1")).toBe(true);
  expect(bad({ path: "a", eq: 1 })).toBe(true);
  expect(bad({ path: "$.a" })).toBe(true);
  expect(bad({ path: "$.a", eq: 1, expr: "x" })).toBe(true);
  expect(bad({ path: "$.a", in: 1 })).toBe(true);
  expect(bad({ path: "$.a", eq: 1 })).toBe(false);
});

it("requires a complete default for adopt_default", () => {
  expect(validateschema(schema, "adopt_default")).toEqual([]);
  const none: Schema = { type: "object", properties: { a: { type: "string" } } };
  expect(validateschema(none, "adopt_default")).toHaveLength(1);
  const partial: Schema = {
    type: "object",
    required: ["a", "b"],
    properties: { a: { type: "string", default: "x" }, b: { type: "string" } },
  };
  expect(validateschema(partial, "adopt_default").length).toBeGreaterThan(0);
  expect(validateschema(none, "hold")).toEqual([]);
});

it("merges defaults including nested objects", () => {
  const nested: Schema = {
    type: "object",
    default: { a: 2 },
    properties: {
      a: { type: "number", default: 1 },
      o: { type: "object", properties: { c: { type: "string", default: "z" } } },
    },
  };
  expect(defaultpayload(nested)).toEqual({ a: 2, o: { c: "z" } });
});

it("validates payloads, honoring visibility", () => {
  expect(validatepayload(schema, { mode: "a", retries: 2 })).toEqual([]);
  expect(validatepayload(schema, { mode: "c" })).toHaveLength(1);
  expect(
    validatepayload(schema, { retries: 9 })
      .map((d) => d.path)
      .sort(),
  ).toEqual(["$.mode", "$.retries"]);
  expect(validatepayload(schema, { mode: "a", auth: { user: "toolong" } })).toHaveLength(1);
  expect(validatepayload(schema, { mode: "a", retries: 1.5 })).toHaveLength(1);
  const needed: Schema = {
    type: "object",
    required: ["k"],
    properties: { f: { type: "boolean" }, k: { type: "string", "x-when": { path: "$.f", eq: true } } },
  };
  expect(validatepayload(needed, { f: false })).toEqual([]);
  expect(validatepayload(needed, { f: true })).toHaveLength(1);
  expect(validatepayload(schema, 3)).toHaveLength(1);
});

it("redacts secrets", () => {
  expect(secretpaths(schema)).toEqual(["$.token", "$.auth.pass"]);
  const payload = { mode: "b", token: "t", auth: { user: "u", pass: "p" } };
  expect(project(schema, payload)).toEqual({ mode: "b", token: "[REDACTED]", auth: { user: "u", pass: "[REDACTED]" } });
  expect(payload.token).toBe("t");
  expect(extract(schema, payload)).toEqual(project(schema, payload));
  expect(extract(schema, payload, "$.token")).toBe("[REDACTED]");
  expect(extract(schema, payload, "$.auth")).toEqual({ user: "u", pass: "[REDACTED]" });
  expect(extract(schema, payload, "$.auth.user")).toBe("u");
  const whole: Schema = {
    type: "object",
    properties: { s: { type: "object", writeOnly: true, properties: { x: { type: "string" } } } },
  };
  expect(secretpaths(whole)).toEqual(["$.s", "$.s.x"]);
  expect(extract(whole, { s: { x: "1" } }, "$.s.x")).toBe("[REDACTED]");
});

it("drives state through the graph", () => {
  const graph = creategraph(schema);
  let calls = 0;
  const off = graph.subscribe(() => calls++);
  let state = graph.state();
  expect(state.valid).toBe(true);
  expect(state.hasdefault).toBe(true);
  expect(state.fields.find((f) => f.key === "token")?.visible).toBe(false);
  expect(graph.payload()).toEqual({ mode: "a", retries: 2 });
  graph.set("mode", "b");
  graph.set("$.token", "secret");
  graph.set("auth.user", "me");
  state = graph.state();
  expect(calls).toBe(3);
  expect(state.fields.find((f) => f.key === "token")?.visible).toBe(true);
  expect(state.fields.find((f) => f.key === "token")?.secret).toBe(true);
  expect(state.fields.find((f) => f.key === "auth")?.children?.[1].secret).toBe(true);
  expect(graph.payload()).toEqual({ mode: "b", token: "secret", retries: 2, auth: { user: "me" } });
  expect(graph.redacted().token).toBe("[REDACTED]");
  graph.set("mode", "a");
  expect(graph.payload()).toEqual({ mode: "a", retries: 2, auth: { user: "me" } });
  graph.set("retries", 99);
  expect(graph.state().valid).toBe(false);
  expect(graph.state().fields.find((f) => f.key === "retries")?.error).toBeDefined();
  graph.reset();
  expect(graph.payload()).toEqual({ mode: "a", retries: 2 });
  off();
  graph.set("mode", "b");
  expect(calls).toBe(6);
});

it("merges initial values over defaults", () => {
  const graph = creategraph(schema, { retries: 4 });
  expect(graph.payload()).toEqual({ mode: "a", retries: 4 });
});
