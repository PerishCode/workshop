<script lang="ts">
import { tick } from "svelte";
import { Skin } from "../../bone";
import type { Sign } from "@workshop/icon";
import Icon from "../mark/Icon.svelte";
import { place } from "./place";
import { bindtelemetry } from "../../telemetry";

export type Menuitem = {
  id?: string;
  label: string;
  icon?: Sign;
  disabled?: boolean;
  danger?: boolean;
  selected?: boolean;
  onclick: () => void;
};

let {
  label,
  items,
  open = $bindable(false),
  align = "start",
  place: prefer = "down",
  size = "md",
  kind = "secondary",
  icon,
}: {
  label: string;
  items: Menuitem[];
  open?: boolean;
  align?: "start" | "end";
  place?: "down" | "up";
  size?: "sm" | "md";
  kind?: "secondary" | "ghost";
  icon?: Sign;
} = $props();

let top = $state(0);
let left = $state(0);
let wrap: HTMLElement;
let trigger: HTMLButtonElement;
let menu = $state<HTMLElement>();
const emit = bindtelemetry();

function position() {
  if (!open || !trigger || !menu) return;
  const box = place(
    trigger.getBoundingClientRect(),
    menu.getBoundingClientRect(),
    { width: window.innerWidth, height: window.innerHeight },
    align,
    prefer,
  );
  top = box.top;
  left = box.left;
}

function next(from: number, delta: number) {
  for (let offset = 0; offset < items.length; offset++) {
    const index = (from + delta * offset + items.length) % items.length;
    if (!items[index]?.disabled) return index;
  }
  return -1;
}

async function show(target: number) {
  const index = next(target, 1);
  open = true;
  await tick();
  try {
    menu?.showPopover?.();
  } catch {}
  position();
  if (index >= 0) menu?.querySelectorAll<HTMLButtonElement>("button")[index]?.focus();
}

function close(restore = true) {
  try {
    menu?.hidePopover?.();
  } catch {}
  open = false;
  if (restore) trigger?.focus();
}

function move(event: KeyboardEvent, index: number) {
  if (!items.length) return;
  switch (event.key) {
    case "Escape":
      close();
      break;
    case "Home":
      show(0);
      break;
    case "End":
      show(next(items.length - 1, -1));
      break;
    case "ArrowDown":
      show(next(index + 1, 1));
      break;
    case "ArrowUp":
      show(next(index - 1, -1));
      break;
    default:
      return;
  }
  event.preventDefault();
}

function blur(event: FocusEvent) {
  if (!wrap?.contains(event.relatedTarget as Node)) close(false);
}

function outside(event: PointerEvent) {
  if (open && !wrap?.contains(event.target as Node)) close(false);
}

function key(event: KeyboardEvent) {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  const start = event.key === "ArrowUp" ? next(items.length - 1, -1) : 0;
  show(start);
}

function pick(item: Menuitem) {
  emit({ component: "Menu", action: "select", label, track: item.id ?? item.label });
  if (item.disabled) return;
  close();
  item.onclick();
}

$effect(() => {
  if (!open || typeof window === "undefined") return;
  const sync = () => position();
  window.addEventListener("scroll", sync, true);
  window.addEventListener("resize", sync);
  return () => {
    window.removeEventListener("scroll", sync, true);
    window.removeEventListener("resize", sync);
  };
});
</script>

<svelte:window onpointerdown={outside} />

{#snippet entry(item: Menuitem, index: number)}
  <button
    type="button"
    role={item.selected !== undefined ? "menuitemradio" : "menuitem"}
    tabindex="-1"
    disabled={item.disabled}
    aria-checked={item.selected !== undefined ? item.selected : undefined}
    class:danger={item.danger}
    class:selected={item.selected}
    onkeydown={(event) => move(event, index)}
    onclick={() => pick(item)}
  >
    {#if item.icon}
      <Icon name={item.icon} size={14} />
    {/if}
    <span>{item.label}</span>
    {#if item.selected}
      <Icon name="check" size={13} />
    {/if}
  </button>
{/snippet}

<div bind:this={wrap} onfocusout={blur}>
  <button
    bind:this={trigger}
    type="button"
    class={kind}
    data-size={size}
    aria-haspopup="menu"
    aria-expanded={open}
    disabled={!items.length}
    onclick={() => (open ? close() : show(0))}
    onkeydown={key}
  >
    {#if icon}
      <Icon name={icon} size={14} />
    {/if}
    {label}
  </button>
  {#if open}
    <section
      popover="manual"
      role="menu"
      aria-label={label}
      style:top={top + "px"}
      style:left={left + "px"}
      bind:this={menu}
      {...Skin("surface")}
    >
      {#each items as item, index (item.id ?? item.label + ":" + index)}
        {@render entry(item, index)}
      {/each}
    </section>
  {/if}
</div>

<style>
@layer component {
  div {
    position: relative;
    display: inline-block;
  }
  div > button {
    height: var(--row);
    padding: 0 0.65rem;
    display: inline-flex;
    align-items: center;
    gap: 0.45em;
    font-size: var(--size);
    font-weight: 600;
  }
  [data-size="sm"] {
    height: var(--compact);
    padding: 0 0.5rem;
    font-size: var(--small);
  }
  .ghost {
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  .ghost:hover {
    color: var(--ink);
    background: var(--hover);
  }
  section {
    position: fixed;
    inset: auto;
    margin: 0;
    z-index: var(--zmenu);
    min-width: 9rem;
    width: max-content;
    max-width: calc(100vw - 1rem);
    max-height: calc(100dvh - 1rem);
    overflow-y: auto;
    padding: 0.25rem;
    border: var(--stroke) solid var(--rim);
    border-radius: var(--radius);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
  }
  section button {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    width: 100%;
    text-align: start;
    border: 0;
    padding: 0.35rem 0.55rem;
    font-size: var(--size);
    background: transparent;
  }
  section button span {
    flex: 1;
  }
  section button.danger {
    color: var(--danger);
  }
  section button.selected {
    color: var(--accent);
    font-weight: 600;
  }
  section button:enabled:hover,
  section button:enabled:focus {
    background: var(--hover);
    color: var(--bright);
  }
  section button.danger:enabled:hover,
  section button.danger:enabled:focus {
    color: var(--danger);
  }
}
</style>
