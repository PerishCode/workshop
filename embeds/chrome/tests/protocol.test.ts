import { describe, expect, it } from "vitest";
import {
  clampchars,
  cleanurl,
  defaulturl,
  inspectable,
  parsebootstrap,
  parserequest,
  pushcapped,
  stripscreenshot,
  truncate,
  wsurl,
} from "@/protocol";

describe("protocol urls", () => {
  it("normalizes daemon urls and converts http/https to ws/wss", () => {
    expect(cleanurl(undefined)).toBe(defaulturl);
    expect(cleanurl("https://workshop.perish///")).toBe("https://workshop.perish");
    expect(wsurl("https://workshop.perish/")).toBe("wss://workshop.perish/api/v1/browser/stream");
    expect(wsurl("https://workshop.perish/", "op-secret")).toBe(
      "wss://workshop.perish/api/v1/browser/stream?token=op-secret",
    );
    expect(wsurl("http://127.0.0.1:8080", "tok en")).toBe("ws://127.0.0.1:8080/api/v1/browser/stream?token=tok+en");
    expect(() => wsurl("ftp://example.com", "x")).toThrow("unsupported protocol");
  });

  it("allows only http and https urls for scripting inspection", () => {
    expect(inspectable("https://workshop.perish/group/1")).toBe(true);
    expect(inspectable("http://localhost:5173")).toBe(true);
    expect(inspectable("chrome://extensions")).toBe(false);
    expect(inspectable("about:blank")).toBe(false);
    expect(inspectable("not a url")).toBe(false);
  });
});

describe("protocol frames", () => {
  it("parses internally tagged, adjacently tagged, and externally tagged requests", () => {
    expect(parserequest(JSON.stringify({ type: "request", id: "1", command: "tabs" }))).toEqual({
      id: "1",
      command: "tabs",
    });
    const adjacent = JSON.stringify({
      type: "request",
      data: { id: "2", command: "dom", tab_id: 9, selector: "#app", max_chars: 4000 },
    });
    expect(parserequest(adjacent)).toEqual({
      id: "2",
      command: "dom",
      tab_id: 9,
      selector: "#app",
      max_chars: 4000,
    });
    expect(
      parserequest(JSON.stringify({ request: { id: "3", command: "navigate", url: "https://workshop.perish" } })),
    ).toEqual({ id: "3", command: "navigate", url: "https://workshop.perish" });
    expect(parserequest(JSON.stringify({ id: "4", command: "screenshot", tab_id: 7 }))).toEqual({
      id: "4",
      command: "screenshot",
      tab_id: 7,
    });
  });

  it("recognizes ping frames and rejects malformed or unknown commands", () => {
    expect(parserequest("ping")).toBe("ping");
    expect(parserequest(JSON.stringify({ type: "ping" }))).toBe("ping");
    expect(parserequest("{bad")).toBeNull();
    expect(parserequest(JSON.stringify({ type: "request", id: "", command: "tabs" }))).toBeNull();
    expect(parserequest(JSON.stringify({ type: "request", id: "1", command: "eval" }))).toBeNull();
  });
});

describe("protocol helpers", () => {
  it("truncates long strings and clamps character budgets", () => {
    expect(clampchars(undefined)).toBe(12000);
    expect(clampchars(10)).toBe(100);
    expect(clampchars(999999)).toBe(200000);
    expect(truncate("hello", 200)).toEqual({ value: "hello", truncated: false });
    expect(truncate("a".repeat(150), 100)).toEqual({ value: "a".repeat(100), truncated: true });
  });

  it("caps ring buffers and strips screenshot data-url headers", () => {
    const ring: number[] = [];
    for (let idx = 1; idx <= 5; idx += 1) pushcapped(ring, idx, 3);
    expect(ring).toEqual([3, 4, 5]);
    expect(stripscreenshot("data:image/png;base64,iVBORw0KGgo=")).toBe("iVBORw0KGgo=");
    expect(stripscreenshot("rawbase64")).toBe("rawbase64");
  });

  it("parses bootstrap config and rejects empty or malformed payloads", () => {
    expect(parsebootstrap({ apiUrl: "https://workshop.perish///", token: " op-secret " })).toEqual({
      apiUrl: "https://workshop.perish",
      token: "op-secret",
    });
    expect(parsebootstrap({ apiUrl: "https://workshop.perish/" })).toEqual({
      apiUrl: "https://workshop.perish",
      token: "",
    });
    expect(parsebootstrap({ token: "tok" })).toEqual({ apiUrl: defaulturl, token: "tok" });
    expect(parsebootstrap({ apiUrl: "   ", token: "   " })).toBeNull();
    expect(parsebootstrap({})).toBeNull();
    expect(parsebootstrap(null)).toBeNull();
    expect(parsebootstrap([])).toBeNull();
  });
});
