<script lang="ts">
import Icon from "../mark/Icon.svelte";
import type { Sign } from "@workshop/icon";
import { bindtelemetry } from "../../telemetry";

let {
  label,
  aria,
  size = "md",
  block = false,
  pill = false,
  kind = "secondary",
  tone,
  submit,
  track,
  disabled,
  busy,
  expanded,
  pulse = false,
  dot = false,
  icon,
  onclick,
}: {
  label?: string;
  aria?: string;
  size?: "sm" | "md";
  block?: boolean;
  pill?: boolean;
  kind?: "primary" | "secondary" | "ghost" | "danger";
  tone?: "neutral" | "accent" | "ok" | "warn" | "danger";
  submit?: boolean;
  disabled?: boolean;
  busy?: boolean;
  expanded?: boolean;
  pulse?: boolean;
  dot?: boolean;
  icon?: Sign;
  onclick?: (event: MouseEvent) => void;
  track?: string;
} = $props();

const emit = bindtelemetry();
</script>

<button
  type={submit ? "submit" : "button"}
  disabled={disabled || busy}
  aria-busy={busy}
  aria-expanded={expanded}
  aria-label={aria ?? (!label ? icon : undefined)}
  class={kind}
  class:block
  class:pill
  class:dot
  class:pulse
  class:icononly={!label}
  data-size={size}
  data-paint={tone}
  onclick={(event) => {
    emit({ component: "Button", action: submit ? "submit" : "activate", label, track });
    onclick?.(event);
  }}
>
  {#if busy}
    <span class="spin" aria-hidden="true"><Icon name="refresh" size={14} /></span>
  {:else if icon}
    <Icon name={icon} size={14} {pulse} />
  {/if}
  {#if label}
    {label}
  {/if}
</button>

<style>
@layer component {
  button {
    justify-self: start;
    height: var(--row);
    padding: 0 0.65rem;
    font-size: var(--size);
    white-space: nowrap;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.45em;
    font-weight: 600;
    transition:
      background-color var(--motion),
      border-color var(--motion),
      color var(--motion),
      box-shadow var(--motion),
      transform var(--motion);
  }
  button:enabled:active {
    transform: translateY(0.5px);
  }
  [data-size="sm"] {
    height: var(--compact);
    padding: 0 0.5rem;
    font-size: var(--small);
  }
  .pill {
    border-radius: var(--pill);
    padding: 0 0.62rem;
    gap: 0.36rem;
    font-family: var(--control);
    letter-spacing: 0.015em;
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
    animation: workshop-dot-pulse 2s ease-in-out infinite;
  }
  .icononly {
    width: var(--row);
    padding: 0;
  }
  [data-size="sm"].icononly {
    width: var(--compact);
    padding: 0;
  }
  .block {
    width: 100%;
  }
  .spin {
    display: inline-flex;
    animation: workshop-spin 0.9s linear infinite;
  }
  @media (prefers-reduced-motion: reduce) {
    .spin,
    .dot.pulse::before {
      animation: none;
    }
    button:enabled:active {
      transform: none;
    }
  }
  @keyframes workshop-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes workshop-dot-pulse {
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
  .secondary,
  .primary {
    box-shadow:
      inset 0 1px 0 var(--sheen),
      0 1px 2px var(--shade);
  }
  .primary,
  .ghost {
    border-color: transparent;
  }
  .ghost {
    background: transparent;
    color: var(--muted);
  }
  .primary:enabled {
    background: var(--accent);
    color: var(--onaccent);
  }
  .primary:enabled:hover {
    background: color-mix(in srgb, var(--accent) 88%, var(--bright));
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--lift);
  }
  .ghost:enabled:hover {
    color: var(--bright);
    background: var(--hover);
    border-color: transparent;
  }
  .secondary:enabled:hover {
    color: var(--bright);
    background: var(--hover);
    border-color: var(--rim);
  }
  .danger:enabled {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 10%, var(--surface));
    border-color: color-mix(in srgb, var(--danger) 36%, var(--edge));
  }
  .danger:enabled:hover {
    background: color-mix(in srgb, var(--danger) 18%, var(--surface));
    border-color: color-mix(in srgb, var(--danger) 54%, var(--edge));
  }
  .pill[data-paint="neutral"]:enabled {
    color: var(--ink);
    background: var(--surface);
    border-color: var(--edge);
  }
  .pill[data-paint="accent"]:enabled {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface));
    border-color: color-mix(in srgb, var(--accent) 34%, var(--edge));
  }
  .pill[data-paint="ok"]:enabled {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 10%, var(--surface));
    border-color: color-mix(in srgb, var(--ok) 34%, var(--edge));
  }
  .pill[data-paint="warn"]:enabled {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 14%, var(--surface));
    border-color: color-mix(in srgb, var(--warn) 44%, var(--edge));
  }
  .pill[data-paint="danger"]:enabled {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 14%, var(--surface));
    border-color: color-mix(in srgb, var(--danger) 48%, var(--edge));
  }
  .pill[data-paint]:enabled:hover {
    border-color: color-mix(in srgb, currentColor 58%, var(--rim));
    background: color-mix(in srgb, currentColor 18%, var(--surface));
  }
  .pill[aria-expanded="true"]:enabled {
    border-color: color-mix(in srgb, currentColor 70%, var(--rim));
    box-shadow:
      0 0 0 2px var(--ring),
      inset 0 1px 0 var(--glint);
  }
}
</style>
