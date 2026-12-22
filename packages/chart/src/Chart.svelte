<script lang="ts">
import { untrack } from "svelte";
import { type Handle, mountchart } from "./echarts";
import type { Option, Renderer } from "./types";

let {
  option,
  height = "14rem",
  renderer = "canvas",
  loading = false,
  empty = false,
  emptytext = "No chart data yet",
  error = null,
  onclick,
}: {
  option: Option;
  height?: string;
  renderer?: Renderer;
  loading?: boolean;
  empty?: boolean;
  emptytext?: string;
  error?: string | null;
  onclick?: (params: unknown) => void;
} = $props();

let host = $state<HTMLDivElement | null>(null);
let handle: Handle | null = null;
let clickref: ((params: unknown) => void) | undefined;

$effect.pre(() => {
  clickref = onclick;
});

function forward(params: unknown) {
  clickref?.(params);
}

$effect(() => {
  const target = host;
  const mode = renderer;
  if (!target || empty || error) return;
  const instance = mountchart(target, { option: untrack(() => option), renderer: mode, onclick: forward });
  handle = instance;
  return () => {
    instance.dispose();
    if (handle === instance) handle = null;
  };
});

$effect(() => {
  const next = option;
  const span = height;
  if (!handle || !span) return;
  handle.update(next);
  handle.resize();
});
</script>

<div class="chart" data-chart style:--chart-height={height}>
  <div class="canvas" bind:this={host} aria-hidden={loading || empty || Boolean(error)}></div>
  {#if error}
    <div class="state danger" role="alert">{error}</div>
  {:else if loading}
    <div class="state loading" aria-busy="true">Loading chart…</div>
  {:else if empty}
    <div class="state muted">{emptytext}</div>
  {/if}
</div>

<style>
@layer component {
  :global([data-scrolling]) [data-chart] .canvas {
    pointer-events: none;
  }
  .chart {
    position: relative;
    width: 100%;
    height: var(--panel-chart-height, var(--chart-height, 14rem));
    min-height: 8rem;
  }
  .canvas {
    width: 100%;
    height: 100%;
  }
  .state {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    text-align: center;
    padding: var(--pad);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--panel) 84%, transparent);
    font-family: var(--font);
    font-size: var(--small);
    color: var(--muted);
  }
  .state.danger {
    color: var(--danger);
    border: var(--stroke) dashed color-mix(in srgb, var(--danger) 40%, var(--edge));
  }
  .state.muted {
    border: var(--stroke) dashed var(--edge);
  }
}
</style>
