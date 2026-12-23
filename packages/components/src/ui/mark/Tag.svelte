<script lang="ts">
import type { Snippet } from "svelte";
import type { Sign } from "@workshop/icon";
import Icon from "./Icon.svelte";

let {
  tone = "neutral",
  dot = false,
  pulse = false,
  mono = false,
  icon,
  title,
  children,
}: {
  tone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  dot?: boolean;
  pulse?: boolean;
  mono?: boolean;
  icon?: Sign;
  title?: string;
  children?: Snippet;
} = $props();

let icononly = $derived(Boolean(icon) && !children);
</script>

<span
  class:dot
  class:pulse
  class:mono
  class:icononly
  data-paint={tone}
  title={title || undefined}
  role={icononly && title ? "img" : undefined}
  aria-label={icononly && title ? title : undefined}
>
  {#if icon}
    <Icon name={icon} size={12} />
  {/if}
  {#if children}
    {@render children()}
  {/if}
</span>

<style>
@layer component {
  span {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-weight: 600;
    justify-self: start;
    font-size: var(--small);
    padding: 0.14em 0.54em;
    border-radius: var(--pill);
    border: var(--stroke) solid color-mix(in srgb, currentColor 24%, transparent);
    box-shadow: inset 0 1px 0 var(--glow);
    font-family: var(--control);
    letter-spacing: 0.015em;
    line-height: 1.45;
    max-width: 100%;
    white-space: nowrap;
  }
  .mono {
    font-family: var(--mono);
    font-weight: 500;
    letter-spacing: -0.01em;
    text-transform: none;
  }
  .icononly {
    justify-content: center;
    width: 1.35rem;
    height: 1.35rem;
    padding: 0;
    border-radius: var(--radius);
    flex-shrink: 0;
  }
  [data-paint="neutral"] {
    border-color: var(--edge);
  }
  .dot::before {
    content: "";
    width: 0.375rem;
    height: 0.375rem;
    border-radius: var(--pill);
    background: currentColor;
    flex-shrink: 0;
  }
  .dot.pulse::before {
    animation: pulse 2s ease-in-out infinite;
  }
  @keyframes pulse {
    0%,
    100% {
      box-shadow: 0 0 0 0 currentColor;
      opacity: 1;
    }
    50% {
      box-shadow: 0 0 0 3px transparent;
      opacity: 0.65;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dot.pulse::before {
      animation: none;
    }
  }
}
</style>
