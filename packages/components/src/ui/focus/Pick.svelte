<script lang="ts">
import { tick } from "svelte";
import type { Sign } from "@workshop/icon";
import { Skin } from "../../bone";
import { bindtelemetry } from "../../telemetry";
import Icon from "../mark/Icon.svelte";
import { place } from "../layer/place";

export type Pickoption = {
  value: string;
  label: string;
  icon?: Sign;
  badge?: string;
  description?: string;
  disabled?: boolean;
};

let {
  label,
  value = $bindable(),
  options,
  disabled,
  name,
  inline = false,
  size = "md",
  placeholder,
  searchable,
}: {
  label: string;
  value?: string;
  options: Pickoption[];
  disabled?: boolean;
  name?: string;
  inline?: boolean;
  size?: "sm" | "md";
  placeholder?: string;
  searchable?: boolean;
} = $props();

const id = $props.id();
const labelid = id + "-label";
const listid = id + "-list";
const emit = bindtelemetry();

let open = $state(false);
let query = $state("");
let active = $state(0);
let pos = $state({ top: 0, left: 0, width: 160 });
let wrap = $state<HTMLElement>();
let trigger = $state<HTMLButtonElement>();
let panel = $state<HTMLElement>();
let searchbox = $state<HTMLInputElement>();

let compact = $derived(inline || size === "sm");
let cansearch = $derived(searchable ?? options.length >= 8);
let current = $derived(options.find((item) => item.value === value) ?? (placeholder ? undefined : options[0]));
let display = $derived(current?.label ?? placeholder ?? "");
let filtered = $derived.by(() => {
  const needle = query.trim().toLowerCase();
  if (!needle) return options;
  return options.filter((item) =>
    [item.label, item.value, item.description ?? ""].some((part) => part.toLowerCase().includes(needle)),
  );
});

function stepindex(list: Pickoption[], from: number, delta: number) {
  const count = list.length;
  if (!count) return -1;
  for (let offset = 0; offset < count; offset++) {
    const index = (from + delta * offset + count) % count;
    if (!list[index]?.disabled) return index;
  }
  return -1;
}

function position() {
  if (!open || !trigger || !panel || typeof window === "undefined") return;
  const rect = trigger.getBoundingClientRect();
  const width = Math.max(Math.round(rect.width), 160);
  const pbox = panel.getBoundingClientRect();
  const box = place(
    rect,
    { width: Math.max(pbox.width, width), height: pbox.height },
    { width: window.innerWidth, height: window.innerHeight },
    "start",
    "down",
  );
  pos = { top: box.top, left: box.left, width };
}

function focusitem(index: number) {
  if (index < 0) return;
  const nodes = panel?.querySelectorAll<HTMLButtonElement>('[role="option"]');
  nodes?.[index]?.focus();
}

async function show(initial?: number) {
  if (disabled) return;
  open = true;
  query = "";
  const selected = options.findIndex((item) => item.value === value && !item.disabled);
  active = initial ?? (selected >= 0 ? selected : stepindex(options, 0, 1));
  await tick();
  try {
    panel?.showPopover?.();
  } catch {}
  position();
  if (cansearch) searchbox?.focus();
  else focusitem(active);
}

function close(restore = true) {
  try {
    panel?.hidePopover?.();
  } catch {}
  open = false;
  query = "";
  if (restore) trigger?.focus();
}

function toggle() {
  if (open) close(true);
  else void show();
}

function choose(option: Pickoption) {
  if (option.disabled) return;
  value = option.value;
  emit({ component: "Pick", action: "select", label, track: option.value });
  close(true);
}

function move(next: number) {
  if (next < 0) return;
  active = next;
  if (!cansearch) focusitem(next);
}

function navkey(event: KeyboardEvent) {
  const dir = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (dir) {
    event.preventDefault();
    move(stepindex(filtered, active + dir, dir));
    return true;
  }
  if (event.key === "Home" || event.key === "End") {
    event.preventDefault();
    const start = event.key === "Home" ? 0 : filtered.length - 1;
    move(stepindex(filtered, start, event.key === "Home" ? 1 : -1));
    return true;
  }
  return false;
}

function triggerkey(event: KeyboardEvent) {
  if (disabled) return;
  if (event.key === "Escape" && open) {
    event.preventDefault();
    event.stopPropagation();
    return close(true);
  }
  if (open && navkey(event)) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const dir = event.key === "ArrowDown" ? 1 : -1;
    return void show(stepindex(options, dir > 0 ? 0 : options.length - 1, dir));
  }
  if ((event.key === "Enter" || event.key === " ") && !open) {
    event.preventDefault();
    void show();
  }
}

function listkey(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    return close(true);
  }
  if (event.key === "Tab") return close(false);
  if (navkey(event)) return;
  if (event.key === "Enter" && !event.isComposing) {
    const picked = filtered[active];
    if (!picked || picked.disabled) return;
    event.preventDefault();
    choose(picked);
  }
}

function outside(event: PointerEvent) {
  if (!open) return;
  const node = event.target as Node | null;
  if (node && (wrap?.contains(node) || panel?.contains(node))) return;
  close(false);
}

$effect(() => {
  if (!open) return;
  const selected = filtered.findIndex((item) => item.value === value && !item.disabled);
  active = selected >= 0 ? selected : stepindex(filtered, 0, 1);
});

$effect(() => {
  if (!open || typeof window === "undefined") return;
  window.addEventListener("scroll", position, true);
  window.addEventListener("resize", position);
  return () => {
    window.removeEventListener("scroll", position, true);
    window.removeEventListener("resize", position);
  };
});
</script>

<svelte:window onpointerdown={outside} />

{#snippet row(option: Pickoption, index: number)}
  {@const selected = option.value === value}
  <button
    type="button"
    role="option"
    tabindex="-1"
    value={option.value}
    disabled={option.disabled}
    aria-selected={selected}
    class="option"
    class:selected
    class:active={index === active}
    onclick={() => choose(option)}
    onpointerenter={() => (active = index)}
    onkeydown={listkey}
  >
    {#if option.icon}
      <Icon name={option.icon} size={14} />
    {/if}
    <span class="main">
      <span class="name">{option.label}</span>
      {#if option.description}
        <span class="desc">{option.description}</span>
      {/if}
    </span>
    {#if option.badge}
      <span class="badge">{option.badge}</span>
    {/if}
    {#if selected}
      <span class="mark" aria-hidden="true"><Icon name="check" size={13} /></span>
    {/if}
  </button>
{/snippet}

{#snippet searchbar()}
  <div class="search">
    <Icon name="search" size={13} />
    <input
      bind:this={searchbox}
      type="search"
      placeholder="Filter…"
      aria-label={"Filter " + label}
      bind:value={query}
      onkeydown={listkey}
    >
  </div>
{/snippet}

<div bind:this={wrap} class="field" class:inline>
  {#if !inline}
    <label id={labelid} for={id}>{label}</label>
  {/if}
  {#if name}
    <input type="hidden" {name} value={value ?? ""}>
  {/if}
  <button
    bind:this={trigger}
    {id}
    type="button"
    class="trigger"
    class:open
    class:compact
    class:placeholder={!current}
    role="combobox"
    aria-expanded={open}
    aria-haspopup="listbox"
    aria-controls={listid}
    aria-label={inline ? label : undefined}
    {disabled}
    onclick={toggle}
    onkeydown={triggerkey}
  >
    {#if current?.icon}
      <Icon name={current.icon} size={14} />
    {/if}
    <span class="text" title={display}>{display}</span>
    {#if current?.badge}
      <span class="badge">{current.badge}</span>
    {/if}
    <span class="arrow" class:open aria-hidden="true"><Icon name="chevron" size={14} /></span>
  </button>
  <section
    bind:this={panel}
    popover="manual"
    id={listid}
    role="listbox"
    hidden={!open}
    class="list"
    class:open
    data-ws-pick-list="true"
    aria-label={inline ? label : undefined}
    aria-labelledby={inline ? undefined : labelid}
    style:top={pos.top + "px"}
    style:left={pos.left + "px"}
    style:min-width={pos.width + "px"}
    {...Skin("surface")}
  >
    {#if cansearch}
      {@render searchbar()}
    {/if}
    <div class="items">
      {#each filtered as option, index (option.value)}
        {@render row(option, index)}
      {:else}
        <div class="empty">No matches</div>
      {/each}
    </div>
  </section>
</div>

<style>
@layer component {
  .field {
    position: relative;
    display: grid;
    gap: 0.35rem;
    min-width: 0;
  }
  .inline {
    display: inline-flex;
    width: auto;
    min-width: var(--pick-min, 9rem);
  }
  .trigger {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    width: 100%;
    height: var(--row);
    min-height: var(--row);
    padding: 0 0.55rem 0 0.65rem;
    background: var(--code);
    color: var(--ink);
    border: var(--stroke) solid var(--edge);
    border-radius: var(--radius);
    text-align: start;
  }
  .inline .trigger {
    width: auto;
    min-width: var(--pick-min, 9rem);
  }
  .compact {
    min-height: var(--compact);
    height: var(--compact);
    padding: 0 0.45rem 0 0.55rem;
    font-size: var(--small);
  }
  .trigger:enabled:hover {
    border-color: var(--rim);
  }
  .trigger.open,
  .trigger:focus-visible {
    outline: none;
    border-color: var(--accent);
    box-shadow: 0 0 0 2px var(--ring);
    background: var(--surface);
  }
  .trigger.placeholder .text {
    color: var(--muted);
  }
  .text,
  .name,
  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .arrow,
  .mark {
    flex: none;
    display: inline-flex;
  }
  .arrow {
    color: var(--muted);
    transform: rotate(90deg);
    transition: transform var(--motion);
  }
  .arrow.open {
    transform: rotate(270deg);
    color: var(--accent);
  }
  .list {
    position: fixed;
    inset: auto;
    margin: 0;
    z-index: var(--zmenu);
    width: max-content;
    max-width: min(24rem, calc(100vw - 1rem));
    max-height: min(20rem, calc(100dvh - 1rem));
    overflow: hidden;
    display: flex;
    flex-direction: column;
    padding: 0.25rem;
    border: var(--stroke) solid var(--rim);
    border-radius: var(--radius);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
  }
  .list:not(.open) {
    display: none;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    padding: 0.15rem 0.25rem 0.3rem;
    border-bottom: var(--stroke) solid var(--edge);
    margin-bottom: 0.2rem;
    color: var(--muted);
  }
  .search input {
    height: var(--compact);
    padding: 0 0.45rem;
    font-size: var(--small);
  }
  .items {
    overflow-y: auto;
    display: grid;
    gap: 0.1rem;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    width: 100%;
    text-align: start;
    border: 0;
    border-radius: var(--radius);
    padding: 0.35rem 0.5rem;
    font-size: var(--size);
    background: transparent;
    color: var(--ink);
  }
  .option:enabled:hover,
  .option.active:enabled {
    background: var(--hover);
    color: var(--bright);
  }
  .option.selected {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    color: var(--accent);
    font-weight: 600;
  }
  .option:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 0.08rem;
  }
  .desc {
    font-size: var(--small);
    font-weight: 400;
    color: var(--muted);
  }
  .badge {
    flex: none;
    padding: 0.05rem 0.35rem;
    border-radius: var(--radius);
    border: var(--stroke) solid var(--edge);
    background: var(--panel);
    color: var(--muted);
    font-family: var(--mono);
    font-size: var(--small);
    font-weight: 500;
  }
  .mark {
    color: var(--accent);
  }
  .empty {
    padding: 0.55rem 0.6rem;
    font-size: var(--small);
    color: var(--muted);
    text-align: center;
  }
}
</style>
