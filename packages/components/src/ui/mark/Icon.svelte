<script lang="ts">
import { signs, type Sign } from "@workshop/icon";
let {
  name,
  size = 16,
  solid = false,
  pulse = false,
}: { name: Sign; size?: number; solid?: boolean; pulse?: boolean } = $props();
let nodes = $derived(signs[name] ?? signs.dot);
</script>
<svg
  class:pulse
  width={size}
  height={size}
  style:width={size / 16 + "rem"}
  style:height={size / 16 + "rem"}
  viewBox="0 0 16 16"
  aria-hidden="true"
  fill={solid ? "currentColor" : "none"}
  fill-rule="evenodd"
  stroke={solid ? "none" : "currentColor"}
  stroke-width={solid ? undefined : 1.75}
  stroke-linecap="round"
  stroke-linejoin="round"
>
  {#each nodes as node}
    {#if node.type === "path"}
      <path d={node.d} />
    {:else if node.type === "circle"}
      <circle cx={node.cx} cy={node.cy} r={node.r} />
    {:else if node.type === "rect"}
      <rect x={node.x} y={node.y} width={node.width} height={node.height} rx={node.rx} />
    {:else if node.type === "line"}
      <line x1={node.x1} y1={node.y1} x2={node.x2} y2={node.y2} />
    {:else if node.type === "polyline"}
      <polyline points={node.points} />
    {:else}
      <polygon points={node.points} />
    {/if}
  {/each}
</svg>
<style>
@layer component {
  svg.pulse {
    animation: workshop-icon-pulse 1.6s ease-in-out infinite;
  }
  @media (prefers-reduced-motion: reduce) {
    svg.pulse {
      animation: none;
    }
  }
  @keyframes workshop-icon-pulse {
    0%,
    100% {
      opacity: 1;
      transform: scale(1);
    }
    50% {
      opacity: 0.45;
      transform: scale(0.92);
    }
  }
}
</style>
