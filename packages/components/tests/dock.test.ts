import { readFileSync } from "node:fs";
import { createRawSnippet } from "svelte";
import { render } from "svelte/server";
import { expect, it } from "vitest";
import { Bubble, Button, Dock, ROOMS } from "@/ui/index";

function snippet(html: string) {
  return createRawSnippet(() => ({ render: () => html }));
}

const source = readFileSync("src/ui/layer/Dock.svelte", "utf8");

it("registers the dock in the layer room", () => {
  expect(ROOMS.Dock).toBe("layer");
});

it("renders a collapsed bar with summary and quota slots and no drawer", () => {
  const { body } = render(Dock, {
    props: {
      label: "Progress dock",
      left: snippet("<span>Workshop · Idle</span>"),
      right: snippet("<span>Gemini 7%</span>"),
      children: snippet("<p>Drawer body</p>"),
    },
  });
  expect(body).toContain("Workshop · Idle");
  expect(body).toContain("Gemini 7%");
  expect(body).toContain('aria-expanded="false"');
  expect(body).toContain('aria-label="Expand Progress dock"');
  expect(body).not.toContain("Drawer body");
});

it("renders the drawer above the bar when open", () => {
  const { body } = render(Dock, {
    props: { open: true, label: "Progress dock", children: snippet("<p>Drawer body</p>") },
  });
  expect(body).toContain('aria-expanded="true"');
  expect(body).toContain('aria-label="Collapse Progress dock"');
  expect(body).toContain("Drawer body");
  expect(body.indexOf("Drawer body")).toBeLessThan(body.indexOf('class="bar'));
  expect(body).toContain('data-open="true"');
});

it("closes on Escape, never blocks pointer events and avoids hex colors", () => {
  expect(source).toContain('"Escape"');
  expect(source).toContain("onkeydown");
  expect(source).toContain("pointer-events: none");
  expect(source).toContain("pointer-events: auto");
  expect(source).toContain("var(--ztoast)");
  expect(source).toContain("var(--rim)");
  expect(source).toContain("var(--glint)");
  expect(source).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
  expect(source).not.toMatch(/\/\*|<!--/);
});

it("hides the chevron toggle when direct pill triggers control the dock", () => {
  const closed = render(Dock, {
    props: {
      toggle: false,
      label: "Progress and quota",
      left: snippet("<button>Status</button>"),
      children: snippet("<p>Popover</p>"),
    },
  }).body;
  expect(closed).toContain("Status");
  expect(closed).not.toContain('aria-label="Expand Progress and quota"');
  expect(closed).not.toContain("Popover");

  const opened = render(Dock, {
    props: {
      open: true,
      toggle: false,
      label: "Progress and quota",
      children: snippet("<p>Popover</p>"),
    },
  }).body;
  expect(opened).toContain("Popover");
  expect(opened).not.toContain('aria-label="Collapse Progress and quota"');
});

it("renders pill buttons and upgraded bubble icons, tones and chips without hex colors", () => {
  const pill = render(Button, {
    props: {
      size: "sm",
      pill: true,
      icon: "decision",
      tone: "warn",
      dot: true,
      pulse: true,
      expanded: true,
      label: "2 decisions · 5m",
    },
  }).body;
  expect(pill).toContain("pill");
  expect(pill).toContain('data-paint="warn"');
  expect(pill).toContain('aria-expanded="true"');
  expect(pill).toContain("<svg");

  const bubble = render(Bubble, {
    props: {
      role: "system",
      author: "Child · legacybot",
      icon: "decision",
      badge: "Decision Resolved",
      tone: "ok",
      chips: [{ label: "Board #37", tone: "neutral" }],
      meta: "10:15",
      children: snippet("<p>Approved</p>"),
    },
  }).body;
  expect(bubble).toContain("Child · legacybot");
  expect(bubble).toContain("Decision Resolved");
  expect(bubble).toContain('data-tone="ok"');
  expect(bubble).toContain("Board #37");
  expect(bubble).toContain("<svg");
  const bubblesrc = readFileSync("src/ui/enclose/Bubble.svelte", "utf8");
  const buttonsrc = readFileSync("src/ui/focus/Button.svelte", "utf8");
  expect(bubblesrc).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
  expect(buttonsrc).not.toMatch(/#[0-9a-fA-F]{3,8}\b/);
});
