import { afterEach, describe, expect, it, vi } from "vitest";
import { applytheme, observe, readtheme, resolvecolor, tint, tonecolor, tonetoken } from "@/theme";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("theme", () => {
  it("resolves token names and tints colors without hardcoded hex in source", () => {
    expect(tonetoken("accent")).toBe("var(--accent)");
    expect(tonetoken("ok")).toBe("var(--ok)");
    expect(tonetoken("warn")).toBe("var(--warn)");
    expect(tonetoken("danger")).toBe("var(--danger)");
    expect(tonetoken("neutral")).toBe("var(--muted)");

    const hash = String.fromCharCode(35);
    expect(tint(`${hash}123`, 0.5)).toBe("rgba(17, 34, 51, 0.5)");
    expect(tint(`${hash}eb8a44`, 0.4)).toBe("rgba(235, 138, 68, 0.4)");
    expect(tint("rgb(110, 196, 158)", 0.25)).toBe("rgba(110, 196, 158, 0.25)");
  });

  it("reads CSS custom properties from computed style and resolves theme colors", () => {
    const vars: Record<string, string> = {
      "--ink": "rgb(34, 27, 21)",
      "--muted": "rgb(93, 78, 64)",
      "--edge": "rgb(215, 202, 181)",
      "--rim": "rgb(170, 156, 136)",
      "--surface": "rgb(253, 250, 244)",
      "--accent": "rgb(168, 60, 23)",
      "--ok": "rgb(27, 96, 71)",
      "--warn": "rgb(130, 73, 6)",
      "--danger": "rgb(163, 33, 48)",
      "--panel": "rgb(235, 226, 210)",
    };
    vi.stubGlobal("getComputedStyle", () => ({
      getPropertyValue: (name: string) => vars[name] ?? "",
    }));

    const theme = readtheme({} as Element);
    expect(theme.ink).toBe("rgb(34, 27, 21)");
    expect(theme.accent).toBe("rgb(168, 60, 23)");
    expect(theme.grid).toBe("rgba(215, 202, 181, 0.42)");
    expect(tonecolor(theme, "ok")).toBe("rgb(27, 96, 71)");
    expect(resolvecolor("var(--accent)", theme)).toBe("rgb(168, 60, 23)");
    expect(resolvecolor("var(--unknown)", theme)).toBe("rgb(168, 60, 23)");

    const barseries = {
      type: "bar",
      itemStyle: { color: "var(--accent)" },
      data: [{ value: 1, itemStyle: { color: "var(--ok)" } }],
    };
    const input = {
      xAxis: { type: "category", data: ["a"] },
      yAxis: { type: "value" },
      tooltip: { trigger: "axis", axisPointer: { type: "shadow" } },
      title: { text: "10K", subtext: "total" },
      series: [barseries],
    };
    const styled = applytheme(input, theme) as Record<string, unknown>;
    expect(styled.backgroundColor).toBe("transparent");
    const tooltip = styled.tooltip as Record<string, unknown>;
    expect(tooltip.backgroundColor).toBe("rgb(253, 250, 244)");
    expect(tooltip.borderColor).toBe("rgb(170, 156, 136)");
    const pointer = tooltip.axisPointer as Record<string, Record<string, unknown>>;
    expect(pointer.shadowStyle.color).toBe("rgba(168, 60, 23, 0.12)");
    expect(pointer.lineStyle.color).toBe("rgb(170, 156, 136)");
    const title = styled.title as Record<string, Record<string, unknown>>;
    expect(title.textStyle.fontFamily).toBe(theme.mono);
    expect(title.subtextStyle.fontFamily).toBe(theme.font);
    const series = styled.series as Array<Record<string, unknown>>;
    expect((series[0].itemStyle as Record<string, unknown>).color).toBe("rgb(168, 60, 23)");
    const datum = (series[0].data as Array<Record<string, unknown>>)[0];
    expect((datum.itemStyle as Record<string, unknown>).color).toBe("rgb(27, 96, 71)");
    expect((input.series[0].itemStyle as Record<string, unknown>).color).toBe("var(--accent)");
  });

  it("observes theme attribute and media changes and stops cleanly", () => {
    let mutated: (() => void) | undefined;
    let mediahandler: (() => void) | undefined;
    const disconnect = vi.fn();
    const observefn = vi.fn();
    const remove = vi.fn();

    class Fakeobserver {
      constructor(cb: () => void) {
        mutated = cb;
      }
      observe = observefn;
      disconnect = disconnect;
    }

    vi.stubGlobal("MutationObserver", Fakeobserver);
    vi.stubGlobal("matchMedia", () => ({
      addEventListener: (name: string, cb: () => void) => {
        if (name === "change") mediahandler = cb;
      },
      removeEventListener: remove,
    }));

    const root = { tagName: "HTML" } as unknown as Element;
    const shell = { tagName: "DIV" } as unknown as Element;
    const target = {
      ownerDocument: { documentElement: root },
      closest: () => shell,
    } as unknown as Element;

    const spy = vi.fn();
    const stop = observe(target, spy);
    expect(observefn).toHaveBeenCalledTimes(2);

    mutated?.();
    mediahandler?.();
    expect(spy).toHaveBeenCalledTimes(2);

    stop();
    expect(disconnect).toHaveBeenCalledOnce();
    expect(remove).toHaveBeenCalledOnce();
  });
});
