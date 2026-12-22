<script lang="ts">
import { tick } from "svelte";
import type { Sign } from "@workshop/icon";
import { Skin } from "../../bone";
import { bindtelemetry } from "../../telemetry";
import Pick from "../focus/Pick.svelte";
import Icon from "../mark/Icon.svelte";
import { place, type Rect } from "./place";
import { buildanchor, hover, inspect, type Hovertarget, type Inspectcontext, type Inspecttarget } from "./inspect";
import type { Loupeanchor } from "./inspect";

let {
  context,
  targets = [],
  onsend,
  label = "Inspect",
}: {
  context: Inspectcontext;
  targets?: Array<{
    id: string;
    label: string;
    icon?: Sign;
    badge?: string;
    description?: string;
    default?: boolean;
  }>;
  onsend?: (anchor: Loupeanchor, comment: string, targetid?: string) => void | boolean | Promise<void | boolean>;
  label?: string;
} = $props();

const emit = bindtelemetry();
let active = $state(false);
let hovered = $state<Hovertarget | null>(null);
let locked = $state<Inspecttarget | null>(null);
let comment = $state("");
let targetid = $state<string | undefined>(undefined);
let sending = $state(false);
let top = $state(0);
let left = $state(0);
let panel = $state<HTMLElement>();
let input = $state<HTMLTextAreaElement>();
let shown = $derived(locked ?? hovered);
let defaulttarget = $derived(targets.find((item) => item.default) ?? targets[0]);
let pickoptions = $derived(
  targets.map((item) => ({
    value: item.id,
    label: item.label,
    icon: item.icon,
    badge: item.badge,
    description: item.description,
  })),
);
let selected = $derived(targets.find((item) => item.id === targetid) ?? defaulttarget);
let selectedlabel = $derived(selected?.label ?? "@forge");

const isown = (target: EventTarget | null) =>
  Boolean(target instanceof Element && (target.closest("[data-ws-loupe]") || target.closest("[data-ws-pick-list]")));
const viewport = () => ({
  width: typeof window === "undefined" ? 1280 : window.innerWidth,
  height: typeof window === "undefined" ? 800 : window.innerHeight,
});
const hudbox = (rect: Rect) => place(rect, { width: 280, height: 34 }, viewport(), "start", "up", 6, 8);

function hidepop() {
  try {
    panel?.hidePopover?.();
  } catch {}
}

function position() {
  if (!locked || !panel || typeof window === "undefined") return;
  const box = place(locked.rect, panel.getBoundingClientRect(), viewport(), "start", "down", 8, 8);
  top = box.top;
  left = box.left;
}

function stop() {
  hidepop();
  active = false;
  hovered = null;
  locked = null;
  comment = "";
  sending = false;
}

function unlock() {
  hidepop();
  locked = null;
  comment = "";
}

function toggle() {
  if (active) {
    emit({ component: "Loupe", action: "close", label: context.surface });
    stop();
    return;
  }
  active = true;
  hovered = null;
  locked = null;
  targetid = defaulttarget?.id;
  emit({ component: "Loupe", action: "open", label: context.surface });
}

async function lock(target: Inspecttarget) {
  locked = target;
  hovered = target;
  if (!targets.some((item) => item.id === targetid)) targetid = defaulttarget?.id;
  emit({ component: "Loupe", action: "pick", label: context.surface });
  await tick();
  try {
    panel?.showPopover?.();
  } catch {}
  position();
  input?.focus();
}

async function submit() {
  const clean = comment.trim();
  if (!locked || !clean || sending) return;
  sending = true;
  emit({ component: "Loupe", action: "submit", label: context.surface });
  try {
    const picked = targetid ?? defaulttarget?.id;
    if ((await onsend?.(buildanchor(context, locked), clean, picked)) !== false) stop();
  } finally {
    sending = false;
  }
}

function handlekey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const key = event.key.toLowerCase();
  const hotkey =
    ((event.metaKey || event.ctrlKey) && event.shiftKey && key === "c") ||
    (event.altKey && event.shiftKey && key === "i");
  if (hotkey) {
    event.preventDefault();
    toggle();
    return;
  }
  if (event.key !== "Escape" || !active || event.defaultPrevented) return;
  event.preventDefault();
  event.stopPropagation();
  if (locked) unlock();
  else stop();
}

function textkey(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    unlock();
    return;
  }
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey) && !event.isComposing) {
    event.preventDefault();
    void submit();
  }
}

$effect(() => {
  if (!active || locked || typeof document === "undefined") return;
  const prev = document.body.style.cursor;
  document.body.style.cursor = "crosshair";
  let frame = 0;
  let pending: Element | null = null;
  let last: Element | null = null;
  const cancel = () => {
    if (frame && typeof cancelAnimationFrame === "function") cancelAnimationFrame(frame);
    frame = 0;
    pending = null;
  };
  const flush = () => {
    const el = pending;
    frame = 0;
    pending = null;
    if (el === last) return;
    last = el;
    hovered = hover(el);
  };
  const onmove = (event: Event) => {
    if (isown(event.target)) return;
    pending = event.target instanceof Element ? event.target : null;
    if (typeof requestAnimationFrame !== "function") flush();
    else if (!frame) frame = requestAnimationFrame(flush);
  };
  const shield = (event: Event) => {
    if (isown(event.target)) return;
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
  };
  const onclick = (event: Event) => {
    if (isown(event.target)) return;
    shield(event);
    cancel();
    const target = inspect(event.target instanceof Element ? event.target : null);
    if (target) void lock(target);
  };
  document.addEventListener("pointermove", onmove, true);
  document.addEventListener("pointerdown", shield, true);
  document.addEventListener("mousedown", shield, true);
  document.addEventListener("click", onclick, true);
  return () => {
    cancel();
    document.body.style.cursor = prev;
    document.removeEventListener("pointermove", onmove, true);
    document.removeEventListener("pointerdown", shield, true);
    document.removeEventListener("mousedown", shield, true);
    document.removeEventListener("click", onclick, true);
  };
});

$effect(() => {
  if (!locked || typeof window === "undefined") return;
  window.addEventListener("scroll", position, true);
  window.addEventListener("resize", position);
  return () => {
    window.removeEventListener("scroll", position, true);
    window.removeEventListener("resize", position);
  };
});
</script>

<svelte:window onkeydown={handlekey} />

{#snippet overlay(target: Hovertarget)}
  {@const hud = hudbox(target.rect)}
  <div
    class="frame"
    data-ws-loupe="frame"
    style:top={target.rect.top + "px"}
    style:left={target.rect.left + "px"}
    style:width={target.rect.width + "px"}
    style:height={target.rect.height + "px"}
  ></div>
  <div class="hud" data-ws-loupe="hud" style:top={hud.top + "px"} style:left={hud.left + "px"} {...Skin("surface")}>
    <span class="comp">{target.component}</span>
    <span class="sel">{target.selector}</span>
    <span class="dim">{target.bounds}</span>
  </div>
{/snippet}

{#snippet popbody(target: Inspecttarget)}
  <header class="head">
    <span class="chip" title={target.component}>{target.component}</span>
    <span class="dim">{target.bounds}</span>
    <button type="button" class="close" aria-label="Cancel inspect" title="Exit inspect (Esc)" onclick={stop}>
      <Icon name="close" size={12} />
    </button>
  </header>
  <code class="selector" title={target.selector}>{target.selector}</code>
  <textarea
    bind:this={input}
    bind:value={comment}
    rows={3}
    aria-label="Inspect feedback"
    placeholder={`描述问题或数据反馈，投递给 ${selectedlabel}…`}
    onkeydown={textkey}
  ></textarea>
  <footer class="foot">
    <div class="dest">
      {#if pickoptions.length}
        <Pick inline size="sm" label="Target secretary" options={pickoptions} bind:value={targetid} />
      {:else}
        <span class="hint">{selectedlabel}</span>
      {/if}
      <span class="hint">⌘↵</span>
    </div>
    <button type="button" class="send" disabled={!comment.trim() || sending} onclick={() => void submit()}>
      <Icon name="send" size={11} />
      <span>{sending ? "Sending…" : "Send"}</span>
    </button>
  </footer>
{/snippet}

<span class="wrap" data-ws-loupe="root">
  <button
    type="button"
    class="trigger"
    class:active
    data-ws-loupe="trigger"
    aria-pressed={active}
    aria-label="Inspect UI element"
    title="Inspect UI element (⌘⇧C / ⌥⇧I)"
    onclick={toggle}
  >
    <Icon name="radar" size={14} />
    <span>{label}</span>
  </button>
  {#if active && shown}
    {@render overlay(shown)}
  {/if}
  {#if active && locked}
    <section
      popover="manual"
      role="dialog"
      aria-label="Inspect element feedback"
      data-ws-loupe="popover"
      class="popover"
      style:top={top + "px"}
      style:left={left + "px"}
      bind:this={panel}
      {...Skin("surface")}
    >
      {@render popbody(locked)}
    </section>
  {/if}
</span>

<style>
@layer component {
  .wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }
  .trigger {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    height: var(--compact);
    padding: 0 0.5rem;
    border-radius: var(--radius);
    border: var(--stroke) solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--small);
    font-weight: 600;
    cursor: pointer;
    transition:
      color var(--motion),
      border-color var(--motion),
      background-color var(--motion);
  }
  .trigger:hover,
  .trigger:focus-visible {
    color: var(--bright);
    background: var(--hover);
    border-color: var(--edge);
  }
  .trigger.active {
    color: var(--accent);
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--surface));
  }
  .frame {
    position: fixed;
    z-index: var(--zmodal);
    pointer-events: none;
    border: 1.5px solid var(--accent);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    box-shadow: 0 0 0 1px var(--ring);
  }
  .hud {
    position: fixed;
    z-index: var(--zmodal);
    pointer-events: none;
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    max-width: min(32rem, calc(100vw - 1rem));
    padding: 0.2rem 0.5rem;
    border: var(--stroke) solid var(--accent);
    border-radius: var(--radius);
    box-shadow: var(--lift);
    font-size: var(--small);
    white-space: nowrap;
  }
  .comp,
  .chip {
    color: var(--bright);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sel,
  .dim,
  .selector,
  .hint {
    font-family: var(--mono);
    font-size: var(--small);
    color: var(--muted);
  }
  .sel {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .popover {
    position: fixed;
    inset: auto;
    margin: 0;
    z-index: var(--zmodal);
    display: grid;
    gap: 0.42rem;
    width: min(22rem, calc(100vw - 1rem));
    padding: 0.6rem;
    border: var(--stroke) solid var(--rim);
    border-radius: var(--radius);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
  }
  .head,
  .foot {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
  }
  .foot {
    justify-content: space-between;
  }
  .dest {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    min-width: 0;
    flex: 1;
    --pick-min: 6.5rem;
  }
  .chip {
    flex: 1;
    min-width: 0;
    font-size: var(--small);
  }
  .close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.4rem;
    height: 1.4rem;
    padding: 0;
    border: var(--stroke) solid transparent;
    border-radius: var(--radius);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .close:hover,
  .close:focus-visible {
    color: var(--bright);
    border-color: var(--edge);
    background: var(--hover);
  }
  .selector {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0.16rem 0.4rem;
    border-radius: var(--radius);
    border: var(--stroke) solid var(--edge);
    background: var(--code);
    color: var(--accent);
  }
  textarea {
    width: 100%;
    min-height: 3.4rem;
    max-height: 9rem;
    resize: vertical;
    padding: 0.42rem 0.5rem;
    border-radius: var(--radius);
    border: var(--stroke) solid var(--edge);
    background: var(--code);
    color: var(--ink);
    font: inherit;
    font-size: var(--small);
    line-height: 1.45;
  }
  textarea:focus {
    outline: none;
    border-color: var(--accent);
  }
  .send {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    height: var(--compact);
    padding: 0 0.6rem;
    border-radius: var(--radius);
    border: var(--stroke) solid var(--accent);
    background: var(--accent);
    color: var(--onaccent);
    font-size: var(--small);
    font-weight: 600;
    cursor: pointer;
  }
  .send:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
}
</style>
