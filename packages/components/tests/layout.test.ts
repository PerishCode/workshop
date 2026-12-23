import { readFileSync } from "node:fs";
import { createRawSnippet } from "svelte";
import { render } from "svelte/server";
import { describe, expect, it } from "vitest";
import { Fold, Pane, ROOMS, Splash, Split, Tag } from "@/ui/index";

const pane = readFileSync("src/ui/enclose/Pane.svelte", "utf8");
const grid = readFileSync("src/ui/arrange/Grid.svelte", "utf8");
const base = readFileSync("src/ui/base.css", "utf8");
const splash = readFileSync("src/ui/document/Splash.svelte", "utf8");
const tagsrc = readFileSync("src/ui/mark/Tag.svelte", "utf8");
const split = readFileSync("src/ui/arrange/Split.svelte", "utf8");

function textsnippet(value: string) {
  return createRawSnippet(() => ({ render: () => value }));
}

describe("layout and scroll contracts", () => {
  it("keeps pane content naturally sized and scrolls vertically", () => {
    expect(pane).toContain("overflow-y: auto");
    expect(pane).toContain("overflow-x: hidden");
    expect(pane).toContain("grid-auto-rows: max-content");
    expect(pane).toContain('target.dataset.scrolling = "true"');
    expect(pane).toContain("delete target.dataset.scrolling");
    expect(pane).toContain("}, 120)");
    expect(pane).toContain("background: var(--deck)");
    expect(pane).toContain(".fill > .body");
    expect(pane).toContain(".column > .body");
    expect(pane).not.toContain("backdrop-filter");
    expect(pane).not.toContain("height: 100%");

    const filled = render(Pane, {
      props: { label: "Full bleed", flow: "fill", children: textsnippet("<div>split</div>") },
    }).body;
    expect(filled).toMatch(/class="[^"]*\bfill\b/);
    expect(filled).toContain('aria-label="Full bleed"');
    expect(filled).toContain("split");

    const stacked = render(Pane, {
      props: { label: "Default", children: textsnippet("<div>content</div>") },
    }).body;
    expect(stacked).not.toContain("fill");
    expect(stacked).toContain("content");
  });

  it("keeps Split edge-to-edge with non-scrolling column shells", () => {
    expect(split).toContain("width: 100%");
    expect(split).toContain("height: 100%");
    expect(split).toContain("grid-template-rows: minmax(0, 1fr)");
    expect(split).toContain("overflow: hidden");
    expect(split).not.toContain("overflow-y: auto");
    expect(split).not.toContain("border-radius");
    expect(split).not.toContain("border: var(--stroke) solid var(--edge)");
  });

  it("relaxes fixed grid columns at the main pane breakpoints", () => {
    expect(grid).toContain("@container (max-width: 58rem)");
    expect(grid).toContain("@container (max-width: 46rem)");
    expect(grid).toContain("grid-template-columns: repeat(2, minmax(0, 1fr))");
    expect(grid).toContain("grid-template-columns: minmax(0, 1fr)");
  });

  it("keeps only horizontal root overscroll suppression", () => {
    expect(base).toContain("overscroll-behavior-x: none");
    expect(base).toContain('[data-bay="stack"]');
    expect(base).toContain("grid-auto-rows: max-content");
    expect(base).not.toContain("overscroll-behavior: none");
    expect(base).not.toContain("overscroll-behavior: contain");
  });

  it("registers and renders semantic-token Splash loading state", () => {
    expect(ROOMS.Splash).toBe("document");
    const fallback = render(Splash).body;
    expect(fallback).toContain('role="status"');
    expect(fallback).toContain('aria-live="polite"');
    expect(fallback).toContain("Loading workspace…");
    expect(fallback).toContain("<svg");

    const custom = render(Splash, {
      props: { label: "Hydrating desk…", detail: "Connecting to daemon" },
    }).body;
    expect(custom).toContain("Hydrating desk…");
    expect(custom).toContain("Connecting to daemon");
    expect(custom).not.toContain("Loading workspace…");

    for (const token of ["--ground", "--edge", "--ink", "--muted", "--accent", "--motion", "--radius"]) {
      expect(splash).toContain(token);
    }
    expect(splash).toContain("prefers-reduced-motion: reduce");
    expect(splash).not.toMatch(/#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})\b/i);
  });

  it("supports icon-only semantic badges and text fallback in Tag using semantic tokens", () => {
    const icononly = render(Tag, {
      props: { tone: "ok", icon: "anchor", title: "resident" },
    }).body;
    expect(icononly).toContain("icononly");
    expect(icononly).toContain('data-paint="ok"');
    expect(icononly).toContain('title="resident"');
    expect(icononly).toContain('role="img"');
    expect(icononly).toContain('aria-label="resident"');
    expect(icononly).toContain("<svg");

    const hybrid = render(Tag, {
      props: { tone: "warn", icon: "feather", title: "routing:light-canary", children: textsnippet("2 light-canary") },
    }).body;
    expect(hybrid).not.toContain("icononly");
    expect(hybrid).toContain('title="routing:light-canary"');
    expect(hybrid).not.toContain('role="img"');
    expect(hybrid).toContain("<svg");
    expect(hybrid).toContain("2 light-canary");

    const textonly = render(Tag, {
      props: { children: textsnippet("custom-tag") },
    }).body;
    expect(textonly).not.toContain("icononly");
    expect(textonly).not.toContain("<svg");
    expect(textonly).toContain("custom-tag");

    expect(tagsrc).not.toMatch(/#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})\b/i);
  });

  it("registers and renders responsive Split panes with optional drawer", () => {
    expect(ROOMS.Split).toBe("arrange");
    const full = render(Split, {
      props: {
        label: "Channel mirror",
        sidebar: textsnippet("<div>threads</div>"),
        aside: textsnippet("<div>inspector</div>"),
        children: textsnippet("<div>timeline</div>"),
      },
    }).body;
    expect(full).toContain('aria-label="Channel mirror"');
    expect(full).toContain("withside");
    expect(full).toContain("withaside");
    expect(full).toContain("threads");
    expect(full).toContain("timeline");
    expect(full).toContain("inspector");

    const closed = render(Split, {
      props: {
        open: false,
        sidebar: textsnippet("<div>threads</div>"),
        aside: textsnippet("<div>inspector</div>"),
        children: textsnippet("<div>timeline</div>"),
      },
    }).body;
    expect(closed).toContain("withside");
    expect(closed).not.toContain("withaside");
    expect(closed).not.toContain("inspector");
  });

  it("registers and renders collapsible Fold disclosure", () => {
    expect(ROOMS.Fold).toBe("mark");
    const collapsed = render(Fold, {
      props: {
        label: "Edited",
        badge: "3 stages",
        tone: "accent",
        children: textsnippet("<div>history</div>"),
      },
    }).body;
    expect(collapsed).toContain('aria-expanded="false"');
    expect(collapsed).toContain("Edited");
    expect(collapsed).toContain("3 stages");
    expect(collapsed).not.toContain("history");

    const expanded = render(Fold, {
      props: {
        label: "Edited",
        badge: "3 stages",
        open: true,
        children: textsnippet("<div>history</div>"),
      },
    }).body;
    expect(expanded).toContain('aria-expanded="true"');
    expect(expanded).toContain("history");
  });
});
