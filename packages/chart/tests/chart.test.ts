import { readFileSync } from "node:fs";
import { createRawSnippet } from "svelte";
import { render } from "svelte/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Chart, Dashgrid, Panel, baroption, mountchart, type Factory, type Instance } from "@/index";

afterEach(() => {
  vi.unstubAllGlobals();
});

function snippet(html: string) {
  return createRawSnippet(() => ({ render: () => html }));
}

describe("Chart, Dashgrid, and Panel SSR", () => {
  it("renders chart container and loading, empty, and error overlays", () => {
    const option = baroption({ categories: ["a"], series: [{ name: "Ops", data: [1] }] });
    const base = render(Chart, { props: { option, height: "16rem" } }).body;
    expect(base).toContain("data-chart");
    expect(base).toContain("--chart-height: 16rem");

    const empty = render(Chart, { props: { option, empty: true, emptytext: "No telemetry" } }).body;
    expect(empty).toContain("No telemetry");
    expect(empty).toContain('aria-hidden="true"');

    const loading = render(Chart, { props: { option, loading: true } }).body;
    expect(loading).toContain('aria-busy="true"');

    const failed = render(Chart, { props: { option, error: "Telemetry failed" } }).body;
    expect(failed).toContain('role="alert"');
    expect(failed).toContain("Telemetry failed");
  });

  it("renders Dashgrid and Panel with clamped spans, badges, and expand state", () => {
    const panel = render(Panel, {
      props: {
        span: 20,
        rows: 0,
        title: "Token Mix",
        subtitle: "Input vs Output vs Cached",
        badge: "64% cache",
        tone: "ok",
        children: snippet("<div>Chart body</div>"),
      },
    }).body;
    expect(panel).toContain("--panel-span: 12");
    expect(panel).toContain("--panel-rows: 1");
    expect(panel).toContain("Token Mix");
    expect(panel).toContain("64% cache");
    expect(panel).toContain("Expand panel");
    expect(panel).toContain("Chart body");

    const expanded = render(Panel, {
      props: {
        title: "Token Mix",
        expanded: true,
        children: snippet("<div>Zoomed chart</div>"),
      },
    }).body;
    expect(expanded).toContain("<dialog");
    expect(expanded).not.toMatch(/<dialog[^>]*\sopen[\s=>]/i);
    expect(expanded).toContain("Collapse panel");
    expect(expanded).toContain("Expanded in detail view");
    expect(expanded).toContain("Zoomed chart");
    expect(readFileSync("src/Chart.svelte", "utf8")).toContain("var(--panel-chart-height, var(--chart-height, 14rem))");
    const panelsource = readFileSync("src/Panel.svelte", "utf8");
    expect(panelsource).toContain("--panel-chart-height: min(60dvh, 32rem)");
    expect(panelsource).toContain("dialog.showModal()");
    expect(panelsource).toContain(".modal[open]");
    expect(panelsource).not.toContain("open={expanded}");

    const grid = render(Dashgrid, {
      props: {
        gap: "1rem",
        rowheight: "12rem",
        children: snippet("<div>Item</div>"),
      },
    }).body;
    expect(grid).toContain("data-dashgrid");
    expect(grid).toContain("--grid-gap: 1rem");
    expect(grid).toContain("--grid-row: 12rem");
    const gridsource = readFileSync("src/Dashgrid.svelte", "utf8");
    expect(gridsource).toContain("container-type: inline-size");
    expect(gridsource).toContain("container-name: dashgrid");
    expect(gridsource).toContain("@container dashgrid (max-width: 64rem)");
    expect(gridsource).toContain("@container dashgrid (max-width: 44rem)");
    expect(gridsource).not.toContain("@media");
    expect(panelsource).toContain("@container dashgrid (max-width: 64rem)");
    expect(panelsource).toContain("grid-column: span 1");
    expect(panelsource).toContain("data-full={clamped >= 10}");
    expect(panelsource).not.toContain("span min(");
    expect(panelsource).not.toMatch(/\.panel\s*\{[^}]*min-height: 0/s);
    expect(panelsource).not.toMatch(/\.content\s*\{[^}]*min-height: 0/s);
    expect(panelsource).toContain("@container dashgrid (max-width: 44rem)");
    expect(panelsource).not.toContain("@media");
  });
});

describe("mountchart lifecycle", () => {
  it("mounts, updates, resizes with RAF throttle, reacts to theme changes, and disposes cleanly", () => {
    const setoption = vi.fn();
    const resize = vi.fn();
    const dispose = vi.fn();
    const on = vi.fn();
    const dispatchaction = vi.fn();
    const instance = {
      setOption: setoption,
      resize,
      dispose,
      on,
      dispatchAction: dispatchaction,
    } as unknown as Instance;
    const factory = vi.fn<Factory>(() => instance);

    let resizecb: (() => void) | undefined;
    const disconnectresize = vi.fn();
    class Fakeresize {
      constructor(cb: () => void) {
        resizecb = cb;
      }
      observe = vi.fn();
      disconnect = disconnectresize;
    }

    let mutatecb: (() => void) | undefined;
    const disconnectmutate = vi.fn();
    class Fakemutation {
      constructor(cb: () => void) {
        mutatecb = cb;
      }
      observe = vi.fn();
      disconnect = disconnectmutate;
    }

    let rafcb: (() => void) | undefined;
    const cancel = vi.fn();
    vi.stubGlobal("ResizeObserver", Fakeresize);
    vi.stubGlobal("MutationObserver", Fakemutation);
    vi.stubGlobal("requestAnimationFrame", (cb: () => void) => {
      rafcb = cb;
      return 42;
    });
    vi.stubGlobal("cancelAnimationFrame", cancel);

    const host = {
      ownerDocument: { documentElement: {} },
      closest: () => null,
    } as unknown as HTMLElement;
    const click = vi.fn();
    const option = baroption({ categories: ["a"], series: [{ name: "Ops", data: [3] }] });
    const handle = mountchart(host, { option, renderer: "svg", onclick: click }, factory);

    expect(factory).toHaveBeenCalledWith(host, undefined, { renderer: "svg" });
    expect(setoption).toHaveBeenCalledWith(expect.any(Object), { notMerge: true, lazyUpdate: false });
    expect(on).toHaveBeenCalledWith("click", click);

    resizecb?.();
    resizecb?.();
    expect(resize).not.toHaveBeenCalled();
    rafcb?.();
    expect(resize).toHaveBeenCalledTimes(1);

    mutatecb?.();
    expect(setoption).toHaveBeenCalledTimes(2);

    handle.update(baroption({ categories: ["b"], series: [{ name: "Ops", data: [5] }] }));
    expect(setoption).toHaveBeenCalledTimes(3);

    resizecb?.();
    handle.dispose();
    expect(cancel).toHaveBeenCalledWith(42);
    expect(disconnectresize).toHaveBeenCalledOnce();
    expect(disconnectmutate).toHaveBeenCalledOnce();
    expect(dispose).toHaveBeenCalledOnce();
  });

  it("hides the tooltip when the nearest scroll ancestor moves", () => {
    const dispatchaction = vi.fn();
    const instance = {
      setOption: vi.fn(),
      resize: vi.fn(),
      dispose: vi.fn(),
      on: vi.fn(),
      dispatchAction: dispatchaction,
    } as unknown as Instance;
    const scroll = vi.fn();
    const parent = {
      parentElement: null,
      addEventListener: (name: string, listener: () => void) => {
        void name;
        scroll.mockImplementation(listener);
      },
      removeEventListener: vi.fn(),
    } as unknown as HTMLElement;
    const host = { parentElement: parent, ownerDocument: { documentElement: {} } } as unknown as HTMLElement;
    vi.stubGlobal("getComputedStyle", () => ({
      overflowY: "auto",
      overflowX: "hidden",
      getPropertyValue: () => "",
    }));

    const handle = mountchart(host, { option: {}, renderer: "svg" }, () => instance);
    scroll();
    expect(dispatchaction).toHaveBeenCalledWith({ type: "hideTip" });
    expect(() => handle.dispose()).not.toThrow();
  });
});
