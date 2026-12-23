<script lang="ts">
import { tick, type Snippet } from "svelte";
import { Skin } from "../../bone";
import Button from "../focus/Button.svelte";
import { anchoroffset, distance, edge as edgelimit, nearbottom, neartop, nextscroll, type Metrics } from "./scroll";

type Anchor = {
  element: HTMLElement | null;
  offset: number;
  height: number;
  top: number;
};

let {
  label,
  key,
  head,
  foot,
  hasolder = false,
  hasnewer = false,
  loadingolder = false,
  loadingnewer = false,
  olderlabel = "Load older",
  newerlabel = "Load newer",
  onolder,
  onnewer,
  children,
}: {
  label?: string;
  key?: string;
  head?: Snippet;
  foot?: Snippet;
  hasolder?: boolean;
  hasnewer?: boolean;
  loadingolder?: boolean;
  loadingnewer?: boolean;
  olderlabel?: string;
  newerlabel?: string;
  onolder?: () => void | Promise<unknown>;
  onnewer?: () => void | Promise<unknown>;
  children: Snippet;
} = $props();

let viewport = $state<HTMLElement>();
let column = $state<HTMLElement>();
let list = $state<HTMLElement>();
let sticky = $state(true);
let far = $state(false);
let jumping = false;
let ready = false;
let last = 0;
let anchor: Anchor | null = null;
let wasolder = false;
let scrollframe = 0;
let snapframe = 0;

function metrics(target: HTMLElement): Metrics {
  return { top: target.scrollTop, height: target.scrollHeight, client: target.clientHeight };
}

function snap() {
  if (!viewport) return;
  viewport.scrollTop = viewport.scrollHeight;
  last = viewport.scrollTop;
  far = false;
  ready = true;
}

function capture() {
  if (!viewport || anchor || sticky) return;
  const element = (list?.firstElementChild as HTMLElement | null) ?? null;
  if (!element) return;
  anchor = {
    element,
    offset: element.getBoundingClientRect().top,
    height: viewport.scrollHeight,
    top: viewport.scrollTop,
  };
}

function restore() {
  if (!viewport || !anchor) return;
  const current = anchor;
  anchor = null;
  if (sticky) {
    snap();
    return;
  }
  if (current.element?.isConnected) {
    const shift = current.element.getBoundingClientRect().top - current.offset;
    if (shift !== 0) {
      viewport.scrollTop += shift;
      last = viewport.scrollTop;
      return;
    }
  }
  viewport.scrollTop = anchoroffset(current.height, viewport.scrollHeight, current.top);
  last = viewport.scrollTop;
}

function triggerolder() {
  if (!hasolder || loadingolder || !onolder) return;
  capture();
  const result = onolder();
  if (result && typeof (result as Promise<unknown>).then === "function") {
    void (result as Promise<unknown>).then(() =>
      tick().then(() => {
        if (!loadingolder) restore();
      }),
    );
    return;
  }
  void tick().then(() => {
    if (!loadingolder) restore();
  });
}

function triggernewer() {
  if (!hasnewer || loadingnewer || !onnewer) return;
  void onnewer();
}

function scrolled() {
  if (!viewport) return;
  const current = metrics(viewport);
  const prev = last;
  const next = nextscroll(current, prev, sticky, jumping);
  if (sticky !== next.pinned) sticky = next.pinned;
  const away = distance(current) > edgelimit;
  if (far !== away) far = away;
  jumping = next.jumping;
  last = current.top;
  if (!ready) return;
  if (
    hasolder &&
    !loadingolder &&
    onolder &&
    current.height > current.client + 4 &&
    current.top < prev &&
    neartop(current)
  ) {
    triggerolder();
  }
  if (hasnewer && !loadingnewer && onnewer && current.top > prev && nearbottom(current)) {
    triggernewer();
  }
}

function schedulescroll() {
  if (scrollframe) return;
  if (typeof requestAnimationFrame === "undefined") {
    scrolled();
    return;
  }
  scrollframe = requestAnimationFrame(() => {
    scrollframe = 0;
    scrolled();
  });
}

function schedulesnap() {
  if (snapframe) return;
  if (typeof requestAnimationFrame === "undefined") {
    snap();
    return;
  }
  snapframe = requestAnimationFrame(() => {
    snapframe = 0;
    if (sticky) snap();
  });
}

function wheeled(event: WheelEvent) {
  if (event.deltaY < 0 && viewport && viewport.scrollHeight > viewport.clientHeight + 4) {
    jumping = false;
    if (sticky) sticky = false;
  }
}

function jump() {
  if (!viewport) return;
  if (hasnewer) triggernewer();
  sticky = true;
  const reduce = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  if (reduce || typeof viewport.scrollTo !== "function") {
    jumping = false;
    snap();
    return;
  }
  jumping = true;
  viewport.scrollTo({ top: viewport.scrollHeight, behavior: "smooth" });
}

$effect(() => {
  void key;
  sticky = true;
  far = false;
  jumping = false;
  ready = false;
  anchor = null;
  wasolder = false;
  void tick().then(() => {
    snap();
    schedulesnap();
  });
});

$effect(() => {
  if (loadingolder) {
    if (!sticky) {
      capture();
      wasolder = true;
    }
    return;
  }
  if (wasolder) {
    wasolder = false;
    void tick().then(restore);
    return;
  }
  if (sticky) void tick().then(schedulesnap);
});

$effect(() => {
  if (!viewport) return;
  const target = viewport;
  target.addEventListener("scroll", schedulescroll, { passive: true });
  target.addEventListener("wheel", wheeled, { passive: true });
  return () => {
    target.removeEventListener("scroll", schedulescroll);
    target.removeEventListener("wheel", wheeled);
    if (scrollframe) {
      cancelAnimationFrame(scrollframe);
      scrollframe = 0;
    }
    if (snapframe) {
      cancelAnimationFrame(snapframe);
      snapframe = 0;
    }
  };
});

$effect(() => {
  if (!viewport || !column || typeof ResizeObserver === "undefined") return;
  const target = viewport;
  const observer = new ResizeObserver(() => {
    if (sticky) {
      schedulesnap();
      return;
    }
    if (anchor && !loadingolder) restore();
    const away = distance(metrics(target)) > edgelimit;
    if (far !== away) far = away;
  });
  observer.observe(target);
  observer.observe(column);
  if (list) observer.observe(list);
  return () => observer.disconnect();
});
</script>

{#snippet edge(show: boolean, busy: boolean, label: string, onclick: () => void)}
  {#if show}
    <div class="edge">
      <Button size="sm" kind="ghost" {busy} disabled={busy} {label} {onclick} />
    </div>
  {/if}
{/snippet}

<section aria-label={label} {...Skin("ground")}>
  {#if head}
    <header>{@render head()}</header>
  {/if}
  <div class="stage">
    <div class="scroll" bind:this={viewport}>
      <div class="column" bind:this={column}>
        {@render edge(hasolder, loadingolder, loadingolder ? "Loading older…" : olderlabel, triggerolder)}
        <div class="items" bind:this={list}>{@render children()}</div>
        {@render edge(hasnewer, loadingnewer, loadingnewer ? "Loading newer…" : newerlabel, triggernewer)}
      </div>
    </div>
    <div class="jump" class:hidden={sticky || (!far && !hasnewer)} aria-hidden={sticky || (!far && !hasnewer)}>
      <Button size="sm" kind="secondary" icon="chevron" label="Latest" onclick={jump} />
    </div>
  </div>
  {#if foot}
    <footer>
      <div class="dock">{@render foot()}</div>
    </footer>
  {/if}
</section>

<style>
@layer component {
  section {
    flex: 1;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  header {
    flex: none;
    padding: 0.45rem 1rem;
    border-bottom: var(--stroke) solid var(--seam);
    background: color-mix(in srgb, var(--deck) 75%, transparent);
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    overflow-anchor: none;
  }
  .column {
    width: 100%;
    max-width: 48rem;
    margin: 0 auto;
    padding: 1.25rem 1rem 2.25rem;
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .items {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }
  .edge {
    display: flex;
    justify-content: center;
    padding: 0.25rem 0;
  }
  .jump {
    position: absolute;
    left: 50%;
    bottom: 0.85rem;
    transform: translate(-50%, 0);
    z-index: var(--zabove);
    transition:
      opacity var(--motion),
      transform var(--motion);
  }
  .jump.hidden {
    opacity: 0;
    pointer-events: none;
    transform: translate(-50%, 0.35rem);
  }
  .jump :global(button) {
    border-radius: var(--pill);
    border-color: var(--rim);
    background: var(--surface);
    box-shadow: var(--shadow);
  }
  .jump :global(svg) {
    transform: rotate(90deg);
  }
  footer {
    flex: none;
    padding: 0.45rem 1rem calc(var(--bar) + 1.35rem);
    border-top: var(--stroke) solid var(--seam);
    background: var(--ground);
  }
  .dock {
    width: 100%;
    max-width: 48rem;
    margin: 0 auto;
  }
}
</style>
