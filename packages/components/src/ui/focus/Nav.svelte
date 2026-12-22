<script lang="ts">
import Icon from "../mark/Icon.svelte";
import type { Sign } from "@workshop/icon";
import { bindtelemetry } from "../../telemetry";

export type Navitem = {
  id: string;
  label: string;
  icon?: Sign;
};

let {
  label,
  items,
  active,
  onselect,
}: {
  label: string;
  items: Navitem[];
  active?: string;
  onselect: (id: string) => void;
} = $props();

const emit = bindtelemetry();
</script>

<nav aria-label={label}>
  {#each items as item (item.id)}
    <button
      type="button"
      aria-current={active === item.id ? "page" : undefined}
      onclick={() => {
        emit({ component: "Nav", action: "select", label, track: item.id });
        onselect(item.id);
      }}
    >
      {#if item.icon}
        <span class="glyph" aria-hidden="true"><Icon name={item.icon} size={14} /></span>
      {/if}
      <span>{item.label}</span>
    </button>
  {/each}
</nav>

<style>
@layer component {
  nav {
    display: flex;
    align-items: stretch;
    align-self: stretch;
    gap: 0.25rem;
  }
  button {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0 0.6rem;
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--size);
    font-weight: 550;
    letter-spacing: 0.01em;
    white-space: nowrap;
    transition: color var(--motion);
  }
  button::after {
    content: "";
    position: absolute;
    left: 0.45rem;
    right: 0.45rem;
    bottom: 0;
    height: 2px;
    border-radius: 2px 2px 0 0;
    background: transparent;
    transition:
      background-color var(--motion),
      opacity var(--motion);
  }
  button:hover {
    color: var(--ink);
  }
  button:hover::after {
    background: var(--rim);
    opacity: 0.5;
  }
  [aria-current="page"] {
    color: var(--bright);
    font-weight: 650;
  }
  [aria-current="page"]::after {
    background: var(--accent);
    opacity: 1;
  }
  .glyph {
    display: inline-flex;
    color: var(--muted);
    transition: color var(--motion);
  }
  button:hover .glyph {
    color: var(--ink);
  }
  [aria-current="page"] .glyph {
    color: var(--accent);
  }
  button:focus-visible {
    outline-offset: -3px;
  }
}
</style>
