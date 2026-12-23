import { readFileSync } from "node:fs";
import { createRawSnippet } from "svelte";
import { render } from "svelte/server";
import { expect, it } from "vitest";
import { flatten, reorder, step } from "@/bone/tree";
import { anchoroffset, nearbottom, neartop, nextscroll, pinned } from "@/ui/enclose/scroll";
import { place } from "@/ui/layer/place";
import * as library from "@/ui/index";

const { ROOMS: rooms, ...components } = library;

function snippet(html: string) {
  return createRawSnippet(() => ({ render: () => html }));
}

it("registers every export exactly once across six bounded rooms", () => {
  expect(Object.keys(components)).toHaveLength(41);
  expect(Object.keys(components).sort()).toEqual(Object.keys(rooms).sort());
  const groups = Object.values(rooms);
  expect([...new Set(groups)].sort()).toEqual(["arrange", "document", "enclose", "focus", "layer", "mark"]);
  for (const group of new Set(groups)) {
    expect(groups.filter((room) => room === group).length).toBeLessThanOrEqual(10);
  }
});

for (const [name, room] of Object.entries(rooms)) {
  it("locates " + name + " in " + room, () => {
    const path = "./" + room + "/" + name + ".svelte";
    const source = readFileSync("src/ui/" + path, "utf8");
    expect(readFileSync("src/ui/index.ts", "utf8")).toContain("default as " + name + ' } from "' + path + '"');
    if (room === "focus") expect(source).toMatch(/<(button|input|select|textarea)\b|tabindex=/);
    if (room === "layer") {
      expect(source).toContain("onkeydown");
      expect(source).toContain('"Escape"');
    }
  });
}

it("renders the dark folio shell by default and accepts tone overrides", () => {
  const { body } = render(library.Shell, {
    props: { desk: true, head: snippet("<h1>Workshop</h1>") },
  });
  expect(body).toContain("Workshop");
  expect(body).toContain('data-tone="dark"');
  expect(body).toContain('data-system="folio"');
  expect(body).toContain("desk");
});

it("links fields and picks to their labels and validation messages", () => {
  const { body } = render(library.Field, { props: { label: "Seat", error: "Required" } });
  const id = body.match(/for="([^"]+)"/)?.[1];
  expect(id).toBeTruthy();
  expect(body).toContain('id="' + id + '"');
  expect(body).toContain('aria-invalid="true"');
  expect(body).toContain('aria-describedby="' + id + '-error"');
  expect(body).toContain('id="' + id + '-error"');

  const secret = render(library.Field, { props: { label: "API Key", secret: true } }).body;
  expect(secret).toContain('type="password"');
  expect(secret).toContain('autocomplete="off"');

  const pick = render(library.Pick, {
    props: { label: "Harness", options: [{ value: "codex", label: "Codex" }] },
  }).body;
  const pickid = pick.match(/for="([^"]+)"/)?.[1];
  expect(pickid).toBeTruthy();
  expect(pick).toContain('id="' + pickid + '"');
  expect(pick).toContain("<svg");
  expect(readFileSync("src/ui/focus/Pick.svelte", "utf8")).not.toContain("<path");
});

it("supports icon-only and busy spinning buttons", () => {
  const pending = render(library.Button, { props: { label: "Save", busy: true, submit: true } }).body;
  expect(pending).toContain("disabled");
  expect(pending).toContain('type="submit"');
  expect(pending).toContain('aria-busy="true"');
  expect(pending).toContain('class="spin');

  const icononly = render(library.Button, { props: { icon: "close", aria: "Close dialog", size: "sm" } }).body;
  expect(icononly).toContain('aria-label="Close dialog"');
  expect(icononly).toContain("icononly");
  expect(icononly).toContain('data-size="sm"');
});

it("supports group and tablist modes with roving keyboard navigation in Segment", () => {
  const items = [
    { value: "a", label: "Seats" },
    { value: "b", label: "Approvals", count: 0 },
  ];
  const { body } = render(library.Segment, { props: { options: items, value: "b", label: "Workbench", mode: "tabs" } });
  expect(body).toContain('role="tablist"');
  expect(body.match(/role="tab"/g)).toHaveLength(2);
  expect(body.match(/aria-selected="true"/g)).toHaveLength(1);
  expect(body).toMatch(/aria-selected="true"[^>]*tabindex="0"[^>]*>Approvals.*<span[^>]*>0<\/span>/);
  const src = readFileSync("src/ui/focus/Segment.svelte", "utf8");
  for (const key of ["ArrowLeft", "ArrowRight", "Home", "End"]) expect(src).toContain(key);
});

it("renders compact controls, pressed segments, roving tree and inline clear action", () => {
  const options = [
    { label: "All", value: "all" },
    { label: "Other", value: "other" },
  ];
  const props = { options, value: "all", label: "Status" };
  expect(render(library.Segment, { props }).body).toMatch(/aria-pressed="true"[^>]*>All/);
  expect(render(library.Search, { props }).body).toMatch(/<svg.*<input.*aria-label="Clear Status".*<svg/s);
  expect(render(library.Search, { props: { label: "Find" } }).body).not.toContain("Clear Find");
  const button = render(library.Button, { props: { label: "Save", size: "sm", block: true } });
  expect(button.body).toContain('data-size="sm"');
  expect(button.body).toContain("block");
  const links = [{ id: "dashboard", label: "Dashboard", icon: "sliders" as const }];
  const nav = render(library.Nav, {
    props: { label: "Control", active: "dashboard", items: links, onselect: () => {} },
  });
  expect(nav.body).toContain('aria-current="page"');
  expect(nav.body).toContain("Dashboard");

  const node = { id: "g1", label: "Release", expanded: true, children: [{ id: "a1", label: "Ada", active: true }] };
  const tree = render(library.Tree, { props: { label: "Groups", items: [node] } }).body;
  expect(tree).toContain('role="tree"');
  expect(tree).toContain('aria-expanded="true"');
  expect(tree).toContain("Ada");
  expect(tree).toContain('tabindex="0"');
  expect(tree).toContain('tabindex="-1"');
  expect(readFileSync("src/ui/focus/Tree.svelte", "utf8")).not.toContain("<svg");
  expect(readFileSync("src/ui/focus/Tree.svelte", "utf8")).toContain(".item.active::before");

  const entries = flatten([node, { id: "g2", label: "Audit", children: [{ id: "a2", label: "Lin" }] }], {});
  expect(entries.map((item) => item.id)).toEqual(["g1", "a1", "g2"]);
  expect(step(entries, "g1", "ArrowDown")).toEqual({ kind: "focus", id: "a1" });
  expect(step(entries, "a1", "ArrowUp")).toEqual({ kind: "focus", id: "g1" });
  expect(step(entries, "a1", "ArrowLeft")).toEqual({ kind: "focus", id: "g1" });
  expect(step(entries, "g1", "ArrowLeft")).toEqual({ kind: "toggle", id: "g1", open: false });
  expect(step(entries, "g2", "ArrowRight")).toEqual({ kind: "toggle", id: "g2", open: true });
  expect(step(entries, "g1", "End")).toEqual({ kind: "focus", id: "g2" });
  expect(step(entries, "g2", "Home")).toEqual({ kind: "focus", id: "g1" });

  expect(reorder(["g1", "g2", "g3"], "g1", "g3", true)).toEqual(["g2", "g3", "g1"]);
  expect(reorder(["g1", "g2", "g3"], "g3", "g1", false)).toEqual(["g3", "g1", "g2"]);
  expect(reorder(["g1", "g2", "g3"], "g1", "g2", false)).toBeUndefined();
  expect(reorder(["g1", "g2"], "g1", "g1", true)).toBeUndefined();

  const audit = {
    id: "g2",
    label: "Audit",
    signal: "heartbeat" as const,
    solid: false,
    tone: "ok" as const,
    badge: "30m",
    badgetone: "ok" as const,
    title: "Active 30m heartbeat",
  };
  const dragtree = render(library.Tree, {
    props: {
      label: "Groups",
      items: [node, audit],
      draggable: true,
      onreorder: () => {},
    },
  }).body;
  expect(dragtree.match(/draggable="true"/g)).toHaveLength(2);
  expect(dragtree).toContain('class="grip');
  expect(dragtree).toContain('class="signal');
  expect(dragtree).toContain('data-badge="ok"');
  expect(dragtree).toContain('title="Active 30m heartbeat"');
  expect(tree).not.toContain('draggable="true"');

  const solidicon = render(library.Icon, {
    props: { name: "alert", size: 13, solid: true, pulse: true },
  }).body;
  expect(solidicon).toContain('fill="currentColor"');
  expect(solidicon).toContain('fill-rule="evenodd"');
  expect(solidicon).toContain('stroke="none"');
  expect(solidicon).toContain("pulse");
});

it("keeps composer auto-height, IME composition safety and sticky thread scroll", () => {
  const composer = render(library.Composer, { props: { label: "Message", placeholder: "Write…" } }).body;
  expect(composer).toContain('aria-label="Message"');
  expect(composer).toContain('placeholder="Write…"');
  expect(composer).toContain('rows="1"');
  expect(composer).not.toContain('class="scope');
  expect(composer).not.toContain('class="top');
  const emptyscope = render(library.Composer, { props: { label: "Message", scope: "" } }).body;
  expect(emptyscope).not.toContain('class="scope');
  expect(emptyscope).not.toContain('class="top');
  const blankscope = render(library.Composer, { props: { label: "Message", scope: "   " } }).body;
  expect(blankscope).not.toContain('class="scope');
  expect(blankscope).not.toContain('class="top');
  const scoped = render(library.Composer, { props: { label: "Message", scope: "atlas" } }).body;
  expect(scoped).toContain('class="scope');
  expect(scoped).toContain("atlas");
  const composersrc = readFileSync("src/ui/focus/Composer.svelte", "utf8");
  expect(composersrc).toContain("isComposing");
  expect(composersrc).toContain("oncompositionstart");
  expect(composersrc).toContain("max-height: 12rem");
  expect(composersrc).toContain("box-shadow");

  expect(pinned({ top: 960, height: 1500, client: 500 })).toBe(true);
  expect(pinned({ top: 900, height: 1500, client: 500 })).toBe(false);
  expect(nextscroll({ top: 820, height: 1500, client: 500 }, 960, true, false)).toEqual({
    pinned: false,
    jumping: false,
  });
  expect(nextscroll({ top: 880, height: 1500, client: 500 }, 800, true, true)).toEqual({
    pinned: true,
    jumping: true,
  });
  expect(nextscroll({ top: 840, height: 1500, client: 500 }, 880, true, true)).toEqual({
    pinned: false,
    jumping: false,
  });
  expect(nextscroll({ top: 965, height: 1500, client: 500 }, 880, false, true)).toEqual({
    pinned: true,
    jumping: false,
  });
  expect(nextscroll({ top: 970, height: 1500, client: 500 }, 990, true, false)).toEqual({
    pinned: false,
    jumping: false,
  });
  const threadsrc = readFileSync("src/ui/enclose/Thread.svelte", "utf8");
  expect(threadsrc).toContain("ResizeObserver");
  expect(threadsrc).toContain("passive: true");
  expect(threadsrc).toContain("overscroll-behavior: contain");
  expect(threadsrc).toContain("Latest");
  expect(threadsrc).toContain("max-width: 48rem");
  expect(neartop({ top: 100, height: 1500, client: 500 })).toBe(true);
  expect(neartop({ top: 200, height: 1500, client: 500 })).toBe(false);
  expect(nearbottom({ top: 900, height: 1500, client: 500 })).toBe(true);
  expect(nearbottom({ top: 800, height: 1500, client: 500 })).toBe(false);
  expect(anchoroffset(1200, 1850, 80)).toBe(730);
  expect(anchoroffset(1200, 1200, 80)).toBe(80);
  const threadidle = render(library.Thread, {
    props: {
      label: "Log",
      hasolder: true,
      hasnewer: true,
      children: snippet("<p>Item</p>"),
    },
  }).body;
  expect(threadidle).toContain("Load older");
  expect(threadidle).toContain("Load newer");
  const threadbusy = render(library.Thread, {
    props: {
      label: "Log",
      hasolder: true,
      hasnewer: true,
      loadingolder: true,
      loadingnewer: true,
      children: snippet("<p>Item</p>"),
    },
  }).body;
  expect(threadbusy).toContain("Loading older…");
  expect(threadbusy).toContain("Loading newer…");
});

it("avoids nested buttons on interactive cards and renders layered overlays cleanly", () => {
  const card = render(library.Card, {
    props: {
      label: "Inspect task",
      onclick: () => {},
      children: snippet('<button type="button">Action</button>'),
      actions: snippet('<button type="button">Extra</button>'),
    },
  }).body;
  expect(card).toMatch(/<button[^>]*class="hit[^"]*"[^>]*><\/button>/);
  expect(card).not.toMatch(/<button[^>]*>(?:(?!<\/button>)[\s\S])*<button/);

  const modal = render(library.Modal, {
    props: {
      open: false,
      title: "Review",
      size: "lg",
      footer: snippet('<button type="button">Submit</button>'),
      children: snippet("<p>Content</p>"),
    },
  }).body;
  expect(modal).toContain('data-size="lg"');
  expect(modal).toContain("<footer");
  expect(modal).toContain("Submit");
  expect(readFileSync("src/ui/layer/Modal.svelte", "utf8")).toContain("if (open && !dialog.open)");

  const toast = render(library.Toast, {
    props: { notes: [{ id: "1", text: "Failed", tone: "danger" }], duration: 4000 },
  }).body;
  expect(toast).toContain('data-paint="danger"');
  expect(toast).toContain("Failed");

  const flippedup = place(
    { left: 20, right: 120, top: 680, bottom: 710, width: 100, height: 30 },
    { width: 160, height: 180 },
    { width: 1024, height: 720 },
    "start",
    "down",
  );
  expect(flippedup.top).toBe(496);
  const flippedleft = place(
    { left: 930, right: 1010, top: 20, bottom: 50, width: 80, height: 30 },
    { width: 180, height: 120 },
    { width: 1024, height: 720 },
    "start",
    "down",
  );
  expect(flippedleft.left).toBe(830);

  const menu = render(library.Menu, {
    props: {
      label: "Actions",
      open: true,
      items: [
        { label: "Active", icon: "check", selected: true, onclick: () => {} },
        { label: "Locked", disabled: true, onclick: () => {} },
        { label: "Delete", icon: "trash", danger: true, onclick: () => {} },
      ],
    },
  }).body;
  expect(menu).toContain('role="menu"');
  expect(menu).toContain('aria-checked="true"');
  expect(menu).toContain("disabled");
  expect(menu).toContain("danger");
  expect(menu).toContain("selected");
});

it("keeps log whitespace, accessible meter values, rules and empty hints", () => {
  const log = render(library.Console, { props: { output: "one\n  two", label: "Build", fill: true, live: true } });
  expect(log.body).toContain('role="log"');
  expect(log.body).toContain("one\n  two");
  expect(log.body).toContain('aria-label="Build"');
  expect(render(library.Console, { props: { output: "" } }).body).toContain("Waiting for output");
  const meter = render(library.Meter, { props: { value: 200, label: "Tokens", max: 300 } });
  expect(meter.body).toContain('aria-valuenow="200"');
  expect(meter.body).toContain("200 / 300");
  const rule = render(library.Rule, { props: { label: "Worktrees" } });
  expect(rule.body).toContain('role="separator"');
  expect(rule.body).toContain("Worktrees");
  const empty = render(library.Empty, { props: { icon: "seat", title: "Empty", hint: "Choose a seat" } });
  expect(empty.body).toContain("Choose a seat");
  const brand = render(library.Brand, { props: { size: 22 } });
  expect(brand.body).toContain('viewBox="0 0 32 32"');
  expect(brand.body).toContain('width="22"');
  expect(brand.body).toContain("width: 1.375rem;");
  expect(readFileSync("src/ui/base.css", "utf8")).not.toContain("font-size: 80%");
  const prose = render(library.Prose, {
    props: { text: "### Plan\n- **Done** with `guard` and [file](file:///tmp/a.rs)\n```ts\nconst x = 1;\n```" },
  });
  expect(prose.body).toMatch(/<h3[^>]*>.*Plan.*<\/h3>/);
  expect(prose.body).toMatch(/<strong[^>]*>Done<\/strong>/);
  expect(prose.body).toMatch(/<code[^>]*>guard<\/code>/);
  expect(prose.body).toContain("const x = 1;");

  const userbubble = render(library.Bubble, {
    props: { role: "user", author: "Operator", meta: "10:00", children: snippet("<p>Hi</p>") },
  }).body;
  expect(userbubble).toContain('class="user');
  expect(userbubble).toContain("Operator");

  const relaybubble = render(library.Bubble, {
    props: {
      role: "relay",
      author: "Board #12 · Leader",
      badge: "BOARD",
      meta: "10:01",
      children: snippet("<p>Wake</p>"),
    },
  }).body;
  expect(relaybubble).toContain('class="relay');
  expect(relaybubble).toContain('class="badge');
  expect(relaybubble).toContain("BOARD");
  expect(relaybubble).toContain("Board #12 · Leader");

  const systembubble = render(library.Bubble, {
    props: {
      role: "system",
      author: "System",
      badge: "SYSTEM · session_retired",
      meta: "#4 · 10:02",
      children: snippet("<p>Session retired</p>"),
    },
  }).body;
  expect(systembubble).toContain('class="system');
  expect(systembubble).toContain("SYSTEM · session_retired");

  const metric = render(library.Text, { props: { kind: "metric", children: snippet("42") } }).body;
  expect(metric).toContain('class="metric');
  expect(metric).toContain("42");
  expect(readFileSync("src/ui/mark/Text.svelte", "utf8")).toContain("font-variant-numeric: tabular-nums");
  expect(readFileSync("src/ui/enclose/Bubble.svelte", "utf8")).toContain("workshop-bubble-pulse");
  expect(readFileSync("src/ui/focus/Button.svelte", "utf8")).toContain("button:enabled:active");
});

it("renders compact two-line tree rows, flush leaf nodes, compact nested guide rail and zero-flow grip", () => {
  const items = [
    {
      id: "g1",
      label: "Release",
      sub: "5 agents · 2 live",
      badge: "30m",
      expanded: true,
      children: [
        { id: "a1", label: "Ada" },
        { id: "g1-sub", label: "Sub-group", sub: "sub-group", children: [] },
      ],
    },
    { id: "g2", label: "Audit" },
  ];
  const body = render(library.Tree, { props: { label: "Groups", items, draggable: true } }).body;
  expect(body).toMatch(/class="stack[ "]/);
  expect(body).toContain("5 agents · 2 live");
  expect(body.match(/class="sub[ "]/g)).toHaveLength(2);
  expect(body.match(/class="[^"]*\btall\b/g)).toHaveLength(2);
  expect(body).not.toContain('class="spacer');
  expect(body.match(/class="toggle[ "]/g)).toHaveLength(1);
  expect(body.match(/class="[^"]*\bleaf\b/g)).toHaveLength(3);
  expect(body).toContain('role="group" class="children');
  const source = readFileSync("src/ui/focus/Tree.svelte", "utf8");
  expect(source).toContain("position: absolute");
  expect(source).toContain("margin-left: 0.25rem");
  expect(source).toContain("padding-left: 0.25rem");
  expect(source).toContain("border-left: var(--stroke) solid var(--edge)");
  expect(source).toContain(".leaf .node");
  expect(source).toContain("max-width: 5rem");
});

it("supports custom combobox Pick with inline compact mode, rich metadata and searchable threshold", () => {
  const options = [
    { value: "a", label: "Alpha", icon: "anvil" as const, badge: "dev", description: "Primary lane" },
    { value: "b", label: "Beta", disabled: true },
  ];
  const stacked = render(library.Pick, { props: { label: "Scope", options: [options[0]], value: "a" } }).body;
  expect(stacked).toContain("Scope");
  expect(stacked).not.toContain("aria-label=");
  expect(stacked).toContain("aria-labelledby=");
  expect(stacked).toContain('role="combobox"');
  expect(stacked).toContain('aria-haspopup="listbox"');
  expect(stacked).toContain('data-ws-pick-list="true"');
  expect(stacked).toContain('popover="manual"');
  expect(stacked).toContain("dev");
  expect(stacked).toContain("Primary lane");
  expect(stacked).not.toContain("<select");

  const inline = render(library.Pick, { props: { label: "Scope", options, inline: true, value: "a" } }).body;
  expect(inline).toContain('aria-label="Scope"');
  expect(inline).not.toContain("<label");
  expect(inline).toContain("disabled");

  const many = Array.from({ length: 8 }, (unused, idx) => ({ value: "v" + idx, label: "Item " + idx }));
  const searchable = render(library.Pick, { props: { label: "Many", options: many, value: "v0" } }).body;
  expect(searchable).toContain('type="search"');
  expect(searchable).toContain('placeholder="Filter…"');

  const src = readFileSync("src/ui/focus/Pick.svelte", "utf8");
  expect(src).toContain("min-height: var(--compact)");
  expect(src).toContain("--pick-min");
  expect(src).toContain("Escape");
  expect(src).not.toContain("<select");
});

it("wraps numeric Grid columns by container width and keeps the track API", () => {
  const fixed = render(library.Grid, { props: { columns: 4, gap: "1rem", children: snippet("<i>x</i>") } }).body;
  expect(fixed).toContain("--cols: 4");
  expect(fixed).toContain("gap: 1rem");
  expect(fixed).toContain('data-bay="grid"');
  const auto = render(library.Grid, { props: { children: snippet("<i>x</i>") } }).body;
  expect(auto).toContain("repeat(auto-fit");
  const source = readFileSync("src/ui/arrange/Grid.svelte", "utf8");
  expect(source).toContain("container-type: inline-size");
  expect(source).toContain("@container (max-width: 58rem)");
  expect(source).toContain("@container (max-width: 46rem)");
});

it("disables horizontal overscroll bounce and clears the dock inside Shell, Pane and base", () => {
  const base = readFileSync("src/ui/base.css", "utf8");
  expect(base).toMatch(/html,\s*body\s*{\s*overscroll-behavior-x: none/);
  expect(base).toContain("overscroll-behavior-x: none");
  const shell = readFileSync("src/ui/document/Shell.svelte", "utf8");
  expect(shell).toContain("overscroll-behavior: contain");
  expect(shell).toContain("16.5rem");
  expect(shell).toContain("workshop.rail");
  expect(readFileSync("src/ui/enclose/Pane.svelte", "utf8")).toContain("padding-bottom: calc(var(--bar) + 1.5rem)");
  const nav = render(library.Shell, { props: { rail: snippet("<p>rail</p>"), main: snippet("<p>main</p>") } }).body;
  expect(nav).toContain('aria-label="Resize navigation"');
});
