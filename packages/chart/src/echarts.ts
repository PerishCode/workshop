import { BarChart, HeatmapChart, LineChart, PieChart } from "echarts/charts";
import { DatasetComponent, GridComponent, LegendComponent, TitleComponent, TooltipComponent } from "echarts/components";
import { init, use } from "echarts/core";
import { CanvasRenderer, SVGRenderer } from "echarts/renderers";
import { applytheme, observe, readtheme } from "./theme";
import type { Instance, Option, Renderer } from "./types";

use([
  BarChart,
  LineChart,
  PieChart,
  HeatmapChart,
  GridComponent,
  TooltipComponent,
  LegendComponent,
  TitleComponent,
  DatasetComponent,
  CanvasRenderer,
  SVGRenderer,
]);

export type Mount = {
  option: Option;
  renderer: Renderer;
  onclick?: (params: unknown) => void;
};

export type Handle = {
  update: (next: Option) => void;
  resize: () => void;
  dispose: () => void;
};

export type Factory = (dom: HTMLElement, theme?: undefined, opts?: { renderer?: Renderer }) => Instance;

export function mountchart(host: HTMLElement, initial: Mount, factory: Factory = init): Handle {
  const chart = factory(host, undefined, { renderer: initial.renderer });
  let current = initial.option;
  let theme = readtheme(host);
  let frame = 0;

  const scrollparent = (element: HTMLElement): HTMLElement | null => {
    let parent = element.parentElement;
    while (parent) {
      const style = getComputedStyle(parent);
      if (/(auto|scroll|overlay)/.test(`${style.overflowY}${style.overflowX}`)) return parent;
      parent = parent.parentElement;
    }
    return null;
  };
  const scroller = scrollparent(host);
  const scroll = () => chart.dispatchAction({ type: "hideTip" });
  scroller?.addEventListener("scroll", scroll, { passive: true });

  const render = () => {
    chart.setOption(applytheme(current, theme), { notMerge: true, lazyUpdate: false });
  };

  render();

  if (initial.onclick) chart.on("click", initial.onclick);

  const schedule = () => {
    if (frame) return;
    if (typeof globalThis.requestAnimationFrame === "function") {
      frame = globalThis.requestAnimationFrame(() => {
        frame = 0;
        chart.resize();
      });
    } else {
      chart.resize();
    }
  };

  let resizer: ResizeObserver | null = null;
  if (typeof ResizeObserver === "function") {
    resizer = new ResizeObserver(() => schedule());
    resizer.observe(host);
  }

  const stop = observe(host, (next) => {
    theme = next;
    render();
  });

  return {
    update(next: Option) {
      current = next;
      render();
    },
    resize() {
      chart.resize();
    },
    dispose() {
      if (frame && typeof globalThis.cancelAnimationFrame === "function") cancelAnimationFrame(frame);
      resizer?.disconnect();
      scroller?.removeEventListener("scroll", scroll);
      stop();
      chart.dispose();
    },
  };
}

export { init, use };
