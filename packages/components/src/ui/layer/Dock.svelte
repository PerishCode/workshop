<script lang="ts">
import type { Snippet } from "svelte";
import Icon from "../mark/Icon.svelte";
import { bindtelemetry } from "../../telemetry";

let {
  open = $bindable(false),
  label = "Activity dock",
  toggle: showtoggle = true,
  onclose,
  left,
  right,
  children,
}: {
  open?: boolean;
  label?: string;
  toggle?: boolean;
  onclose?: () => void;
  left?: Snippet;
  right?: Snippet;
  children?: Snippet;
} = $props();

const id = $props.id();
const emit = bindtelemetry();

function flip() {
  emit({ component: "Dock", action: open ? "close" : "open", label });
  open = !open;
  if (!open) onclose?.();
}

function close(event: KeyboardEvent) {
  if (event.key !== "Escape" || event.defaultPrevented || !open) return;
  emit({ component: "Dock", action: "close", label, track: "escape" });
  open = false;
  onclose?.();
}
</script>

<svelte:window onkeydown={close} />

{#snippet control()}
  <button
    type="button"
    class="toggle"
    aria-expanded={open}
    aria-controls={id + "-body"}
    aria-label={(open ? "Collapse " : "Expand ") + label}
    onclick={flip}
  >
    <Icon name="chevron" size={14} />
  </button>
{/snippet}

<aside aria-label={label} data-open={open}>
  <div class="shell">
    {#if open && children}
      <section id={id + "-body"} class="drawer" aria-label={label + " details"}>
        {@render children()}
      </section>
    {/if}
    <div class="bar" class:direct={!showtoggle}>
      <div class="left">{@render left?.()}</div>
      <div class="right">{@render right?.()}</div>
      {#if showtoggle}
        {@render control()}
      {/if}
    </div>
  </div>
</aside>

<style>
@layer component {
  aside {
    position: fixed;
    right: 1rem;
    bottom: 0.75rem;
    z-index: var(--ztoast);
    width: min(56rem, calc(100vw - 2rem));
    pointer-events: none;
    font-family: var(--font);
    font-size: var(--size);
    color: var(--ink);
  }
  .shell {
    display: grid;
    gap: 0.4rem;
    justify-items: end;
  }
  .drawer,
  .bar {
    pointer-events: auto;
    background: color-mix(in srgb, var(--deck) 92%, transparent);
    backdrop-filter: blur(12px);
    border: var(--stroke) solid var(--rim);
    border-radius: var(--radius);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
  }
  .drawer {
    width: 100%;
    max-height: min(62dvh, 28rem);
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--pad);
    border-bottom: var(--stroke) solid var(--seam);
    animation: rise var(--motion) ease-out;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: var(--gap);
    max-width: 100%;
    min-height: var(--bar);
    padding: 0.3rem 0.4rem 0.3rem 0.75rem;
  }
  .bar.direct {
    padding: 0.3rem 0.55rem;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .left {
    flex: 1 1 auto;
    flex-wrap: wrap;
  }
  .right {
    flex: 0 1 auto;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .toggle {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: var(--row);
    height: var(--row);
    padding: 0;
    color: var(--muted);
    background: transparent;
    border: var(--stroke) solid transparent;
    border-radius: var(--radius);
    cursor: pointer;
    transition:
      background-color var(--motion),
      color var(--motion),
      transform var(--motion);
  }
  .toggle :global(svg) {
    transform: rotate(-90deg);
    transition: transform var(--motion);
  }
  [data-open="true"] .toggle :global(svg) {
    transform: rotate(90deg);
  }
  .toggle:hover {
    color: var(--ink);
    background: var(--hover);
  }
  .toggle:focus-visible {
    outline: 2px solid var(--ring);
    outline-offset: 1px;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(0.5rem);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .drawer {
      animation: none;
    }
    .toggle :global(svg) {
      transition: none;
    }
  }
}
</style>
