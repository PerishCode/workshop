import { readFileSync } from "node:fs";
import { render } from "svelte/server";
import { afterEach, expect, it, vi } from "vitest";

const contexts = new Map<symbol, unknown>();

vi.mock("svelte", () => ({
  getContext: (key: symbol) => contexts.get(key),
  setContext: (key: symbol, value: unknown) => {
    contexts.set(key, value);
    return value;
  },
}));

import { bindtelemetry, flush, settelemetry, telemetry, telemetryscope, type Telemetryevent } from "@/telemetry/index";
import Loupe from "@/ui/layer/Loupe.svelte";
import { buildanchor, component, hover, inspect, picknode, sanitize, selector } from "@/ui/layer/inspect";
import Prose from "@/ui/mark/Prose.svelte";
import Brief from "@/ui/focus/Brief.svelte";

afterEach(() => {
  contexts.clear();
  settelemetry(null);
  flush();
  vi.unstubAllGlobals();
});

it("inherits and merges surface and group_id from Svelte context scopes", () => {
  const captured: Telemetryevent[] = [];
  settelemetry((events) => {
    captured.push(...events);
  });

  let current = "grp-alpha";
  telemetryscope(() => ({ surface: "board", group_id: current }));
  telemetryscope({ surface: "dock" });

  const emit = bindtelemetry();
  emit({ component: "Button", action: "click", label: "Status", track: "dock-status" });
  current = "grp-beta";
  emit({ component: "Composer", action: "submit", label: "Group message", track: "board-post" });
  flush();

  expect(captured).toHaveLength(2);
  expect(captured[0]).toMatchObject({
    component: "Button",
    action: "click",
    label: "Status",
    track: "dock-status",
    surface: "dock",
    group_id: "grp-alpha",
  });
  expect(captured[1]).toMatchObject({
    component: "Composer",
    action: "submit",
    label: "Group message",
    track: "board-post",
    surface: "dock",
    group_id: "grp-beta",
  });
});

it("strictly strips content, form inputs and secrets from telemetry events", () => {
  const captured: Telemetryevent[] = [];
  settelemetry((events) => {
    captured.push(...events);
  });

  telemetry({
    component: "Composer",
    action: "submit",
    label: "Message Ada",
    track: "agent-send",
    ...({
      text: "secret message body",
      body: "do not log",
      value: "draft text",
      payload: { api_key: "sk-live-secret" },
      secret: "top-secret",
    } as Record<string, unknown>),
  } as Parameters<typeof telemetry>[0]);
  flush();

  expect(captured).toHaveLength(1);
  const serialized = JSON.stringify(captured[0]);
  expect(serialized).not.toContain("secret message body");
  expect(serialized).not.toContain("do not log");
  expect(serialized).not.toContain("draft text");
  expect(serialized).not.toContain("sk-live-secret");
  expect(serialized).not.toContain("top-secret");
  expect(Object.keys(captured[0]).sort()).toEqual(["action", "component", "label", "track", "ts"]);
});

it("swallows sink failures silently so offline or demo modes never throw", async () => {
  settelemetry(async () => {
    throw new Error("offline");
  });
  telemetry({ component: "Button", action: "click", label: "Retry" });
  expect(() => flush()).not.toThrow();
  await Promise.resolve();
});

it("wires bindtelemetry across interactive components without logging composer or interact values", () => {
  const files = [
    "src/ui/focus/Button.svelte",
    "src/ui/focus/Segment.svelte",
    "src/ui/focus/Nav.svelte",
    "src/ui/focus/Pick.svelte",
    "src/ui/focus/Composer.svelte",
    "src/ui/focus/Interact.svelte",
    "src/ui/layer/Menu.svelte",
    "src/ui/layer/Dock.svelte",
    "src/ui/enclose/Bubble.svelte",
    "src/ui/layer/Loupe.svelte",
  ];
  for (const file of files) {
    const source = readFileSync(file, "utf8");
    expect(source, file).toContain("bindtelemetry()");
  }
  const composer = readFileSync("src/ui/focus/Composer.svelte", "utf8");
  expect(composer).toContain('component: "Composer"');
  expect(composer).not.toMatch(/emit\(\{[^}]*\bvalue\b/);
  const interact = readFileSync("src/ui/focus/Interact.svelte", "utf8");
  expect(interact).toContain("duration_ms");
  expect(interact).not.toMatch(/emit\(\{[^}]*\b(payload|secret)\b/);
});

it("inspects DOM nodes, snaps SVG children to hosts, masks password inputs, and builds global anchors", () => {
  const mk = (
    tag: string,
    opts: {
      id?: string;
      attrs?: Record<string, string>;
      classes?: string[];
      text?: string;
      html?: string;
      parent?: Element | null;
      closest?: (sel: string) => Element | null;
    } = {},
  ) => {
    const attrs = Object.entries(opts.attrs ?? {}).map(([name, value]) => ({ name, value }));
    const node = {
      tagName: tag.toUpperCase(),
      id: opts.id ?? "",
      attributes: attrs,
      classList: opts.classes ?? [],
      textContent: opts.text ?? "",
      outerHTML: opts.html ?? `<${tag}></${tag}>`,
      parentElement: opts.parent ?? null,
      getAttribute: (name: string) => opts.attrs?.[name] ?? null,
      closest: opts.closest ?? (() => null),
      getBoundingClientRect: () => ({ left: 12, right: 112, top: 24, bottom: 54, width: 100, height: 30 }),
    };
    return node as unknown as Element;
  };

  const nav = mk("nav", { attrs: { "aria-label": "Control Plane" } });
  const btn = mk("button", {
    attrs: { "data-ws-component": "Channels", "aria-label": "Channels" },
    classes: ["navbtn", "s-abc123"],
    text: "Channels",
    html: '<button aria-label="Channels"><input type="password" value="top-secret" /></button>',
    parent: nav,
  });
  const path = mk("path", { parent: btn, closest: (sel) => (sel.includes("button") ? btn : null) });
  const own = mk("button", { closest: (sel) => (sel === "[data-ws-loupe]" ? nav : null) });
  const picklist = mk("button", { closest: (sel) => (sel === "[data-ws-pick-list]" ? nav : null) });

  expect(picknode(own)).toBeNull();
  expect(picknode(picklist)).toBeNull();
  expect(picknode(path)).toBe(btn);
  expect(selector(btn)).toBe('nav[aria-label="Control Plane"] > button[data-ws-component="Channels"]');
  expect(component(btn)).toBe("Control Plane › Channels");
  expect(sanitize(btn)).toContain('value="***"');
  expect(sanitize(btn)).not.toContain("top-secret");

  vi.stubGlobal("getComputedStyle", () => ({
    display: "inline-flex",
    position: "relative",
    fontSize: "12px",
    color: "rgb(255, 255, 255)",
    backgroundColor: "transparent",
  }));
  const target = inspect(path)!;
  expect(target.bounds).toBe("100x30 @ (12,24)");
  expect(target.styles).toContain("display:inline-flex");
  expect(target.styles).toContain("font-size:12px");

  const anchor = buildanchor({ surface: "dashboard", route: "#/dashboard" }, target);
  expect(anchor.scope).toBe("element");
  expect(anchor.group_id).toBeNull();
  expect(anchor.group_title).toBe("Global Workbench");
  expect(anchor.selector).toBe(target.selector);
  expect(anchor.component).toBe("Control Plane › Channels");
  expect(anchor.bounds).toBe("100x30 @ (12,24)");
});

it("renders Loupe global inspector trigger, Prose code-block copy button, and clean Brief", () => {
  const body = render(Loupe, {
    props: {
      context: { surface: "dashboard", route: "#/dashboard" },
      targets: [
        { id: "agt-forge", label: "@forge", icon: "anvil", default: true },
        { id: "agt-atlas", label: "@atlas", icon: "radar" },
      ],
    },
  }).body;
  expect(body).toContain('data-ws-loupe="trigger"');
  expect(body).toContain('aria-label="Inspect UI element"');
  expect(body).toContain("Inspect");

  const loupesrc = readFileSync("src/ui/layer/Loupe.svelte", "utf8");
  expect(loupesrc).toContain('component: "Loupe"');
  expect(loupesrc).toContain("stopImmediatePropagation");
  expect(loupesrc).toContain('event.key === "Escape"');
  expect(loupesrc).toContain('popover="manual"');
  expect(loupesrc).toContain('key === "c"');
  expect(loupesrc).toContain('key === "i"');
  expect(loupesrc).toContain("[data-ws-pick-list]");
  expect(loupesrc).toContain("Target secretary");
  expect(loupesrc).toContain("selectedlabel");
  expect(loupesrc).toContain("requestAnimationFrame");
  expect(loupesrc).toContain("cancelAnimationFrame");
  expect(loupesrc).toContain("hovered = hover(el)");
  expect(loupesrc).toContain("const target = inspect(");
  expect(loupesrc).not.toContain("hovered = inspect(");
  expect(loupesrc).not.toMatch(/emit\(\{[^}]*:\s*(comment|html|excerpt|payload)\b/);

  const prose = render(Prose, { props: { text: "```ts\nconst ok = true;\n```" } }).body;
  expect(prose).toContain('class="codeblock');
  expect(prose).toContain('class="copybtn');
  expect(prose).toContain('aria-label="Copy code"');
  expect(prose).toContain("const ok = true;");
  const prosesrc = readFileSync("src/ui/mark/Prose.svelte", "utf8");
  expect(prosesrc).toContain("navigator.clipboard?.writeText");
  expect(prosesrc).toContain('data-copied={copied === idx ? "true" : undefined}');
  expect(prosesrc).toContain("1500");
  expect(prosesrc).toContain("clearTimeout(timer)");
  expect(prosesrc).not.toMatch(/#[0-9a-f]{3,8}\b/i);

  const brief = render(Brief, {
    props: { provenance: { group: "Core", task: "P-68" } },
  }).body;
  expect(brief).toContain("Core");
  expect(brief).not.toContain('aria-label="Feedback:');
});

it("keeps hover inspection lightweight and runs heavy serialization only in inspect", () => {
  const clone = vi.fn(() => {
    throw new Error("cloneNode must not run on hover");
  });
  const htmlget = vi.fn(() => {
    throw new Error("outerHTML must not run on hover");
  });
  const styleget = vi.fn(() => ({
    display: "block",
    position: "static",
    fontSize: "13px",
    color: "rgb(0, 0, 0)",
    backgroundColor: "transparent",
  }));
  vi.stubGlobal("getComputedStyle", styleget);
  const el = {
    tagName: "SECTION",
    id: "",
    attributes: [{ name: "data-ws-component", value: "Panel" }],
    classList: [],
    parentElement: null,
    cloneNode: clone,
    getAttribute: (name: string) => (name === "data-ws-component" ? "Panel" : null),
    closest: () => null,
    getBoundingClientRect: () => ({ left: 4, right: 104, top: 8, bottom: 58, width: 100, height: 50 }),
  };
  Object.defineProperty(el, "textContent", {
    get: () => {
      throw new Error("textContent must not run on hover container");
    },
  });
  Object.defineProperty(el, "outerHTML", { get: htmlget });

  const lightweight = hover(el as unknown as Element)!;
  expect(lightweight).toEqual({
    selector: 'section[data-ws-component="Panel"]',
    component: "Panel",
    bounds: "100x50 @ (4,8)",
    rect: { left: 4, right: 104, top: 8, bottom: 58, width: 100, height: 50 },
  });
  expect(clone).not.toHaveBeenCalled();
  expect(htmlget).not.toHaveBeenCalled();
  expect(styleget).not.toHaveBeenCalled();
  expect(hover(null)).toBeNull();
});
