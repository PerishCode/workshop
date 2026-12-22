<script lang="ts">
import type { Snippet } from "svelte";
import type { Tone } from "./types";

let {
  span = 6,
  rows = 1,
  title,
  subtitle,
  badge,
  tone = "neutral",
  loading = false,
  error = null,
  expandable = true,
  expanded = $bindable(false),
  actions,
  children,
}: {
  span?: number;
  rows?: number;
  title: string;
  subtitle?: string;
  badge?: string;
  tone?: Tone;
  loading?: boolean;
  error?: string | null;
  expandable?: boolean;
  expanded?: boolean;
  actions?: Snippet;
  children: Snippet;
} = $props();

const heading = $props.id();
let dialog = $state<HTMLDialogElement | null>(null);
let clamped = $derived(Math.min(12, Math.max(1, Math.round(span))));
let rowcount = $derived(Math.min(4, Math.max(1, Math.round(rows))));

$effect(() => {
  if (!dialog) return;
  if (expanded) {
    if (typeof dialog.showModal === "function") {
      if (dialog.open && !dialog.matches?.(":modal")) dialog.close();
      if (!dialog.open) dialog.showModal();
    } else {
      dialog.open = true;
    }
  } else if (dialog.open) {
    if (typeof dialog.close === "function") dialog.close();
    else dialog.open = false;
  }
});

function close() {
  if (expanded) expanded = false;
}
</script>

{#snippet toggleicon(zoomed: boolean)}
  <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5">
    {#if zoomed}
      <polyline points="6 2 6 6 2 6" />
      <polyline points="10 14 10 10 14 10" />
    {:else}
      <polyline points="10 2 14 2 14 6" />
      <polyline points="6 14 2 14 2 10" />
    {/if}
  </svg>
{/snippet}

{#snippet headingrow(zoomed: boolean)}
  <div class="titlerow">
    <h3 id={zoomed ? `${heading}-modal` : heading}>{title}</h3>
    {#if badge}
      <span class="badge" data-tone={tone}>{badge}</span>
    {/if}
  </div>
{/snippet}

{#snippet expandbutton(zoomed: boolean)}
  {#if expandable}
    <button
      type="button"
      class="toggle"
      aria-label={zoomed ? "Collapse panel" : "Expand panel"}
      aria-expanded={expanded}
      onclick={() => (expanded = !expanded)}
    >
      {@render toggleicon(zoomed)}
    </button>
  {/if}
{/snippet}

{#snippet header(zoomed: boolean)}
  <header class="head">
    <div class="titles">
      {@render headingrow(zoomed)}
      {#if subtitle}
        <p class="sub">{subtitle}</p>
      {/if}
    </div>
    <div class="tools">
      {#if actions}
        {@render actions()}
      {/if}
      {@render expandbutton(zoomed)}
    </div>
  </header>
{/snippet}

{#snippet body()}
  {#if error}
    <div class="alert" role="alert">{error}</div>
  {:else if loading}
    <div class="busy" aria-busy="true">{@render children()}</div>
  {:else}
    {@render children()}
  {/if}
{/snippet}

<section
  class="panel"
  data-panel
  data-full={clamped >= 10}
  data-tone={tone}
  style:--panel-span={clamped}
  style:--panel-rows={rowcount}
  aria-labelledby={heading}
>
  {@render header(false)}
  <div class="content">
    {#if !expanded}
      {@render body()}
    {:else}
      <div class="placeholder">Expanded in detail view</div>
    {/if}
  </div>
</section>

{#if expanded}
  <dialog
    bind:this={dialog}
    class="modal"
    aria-labelledby={`${heading}-modal`}
    oncancel={(event) => {
      event.preventDefault();
      close();
    }}
    onkeydown={(event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      }
    }}
    onpointerdown={(event) => {
      if (event.target === dialog) {
        event.preventDefault();
        close();
      }
    }}
  >
    <div class="sheet" data-tone={tone}>
      {@render header(true)}
      <div class="zoom">{@render body()}</div>
    </div>
  </dialog>
{/if}

<style>
@layer component {
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    grid-column: span var(--panel-span, 6);
    grid-row: span var(--panel-rows, 1);
    background: var(--surface);
    color: var(--ink);
    border: var(--stroke) solid var(--edge);
    border-radius: var(--radius);
    padding: 0.7rem var(--pad);
    gap: 0.55rem;
    box-shadow:
      inset 0 1px 0 var(--sheen),
      var(--lift);
    overflow: hidden;
    transition:
      border-color var(--motion),
      box-shadow var(--motion);
  }
  .panel:hover {
    border-color: var(--rim);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--lift);
  }
  .panel::before {
    content: "";
    position: absolute;
    inset: 0 auto auto 0;
    right: 0;
    height: 2px;
    background: var(--edge);
    pointer-events: none;
  }
  [data-tone="accent"]::before {
    background: var(--accent);
  }
  [data-tone="ok"]::before {
    background: var(--ok);
  }
  [data-tone="warn"]::before {
    background: var(--warn);
  }
  [data-tone="danger"]::before {
    background: var(--danger);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.5rem;
    padding-bottom: 0.5rem;
    border-bottom: var(--stroke) solid var(--seam);
  }
  .titles {
    min-width: 0;
    display: grid;
    gap: 0.12rem;
  }
  .titlerow {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  h3 {
    margin: 0;
    font-family: var(--font);
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--bright, var(--ink));
  }
  .sub {
    margin: 0;
    font-family: var(--font);
    font-size: var(--small);
    color: var(--muted);
  }
  .badge {
    font-family: var(--mono);
    font-size: var(--small);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    padding: 0.14em 0.52em;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--edge);
    background: var(--panel);
    color: var(--muted);
    white-space: nowrap;
  }
  .badge[data-tone="accent"] {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 11%, var(--surface));
    border-color: color-mix(in srgb, var(--accent) 32%, var(--edge));
  }
  .badge[data-tone="ok"] {
    color: var(--ok);
    background: color-mix(in srgb, var(--ok) 11%, var(--surface));
    border-color: color-mix(in srgb, var(--ok) 32%, var(--edge));
  }
  .badge[data-tone="warn"] {
    color: var(--warn);
    background: color-mix(in srgb, var(--warn) 11%, var(--surface));
    border-color: color-mix(in srgb, var(--warn) 32%, var(--edge));
  }
  .badge[data-tone="danger"] {
    color: var(--danger);
    background: color-mix(in srgb, var(--danger) 11%, var(--surface));
    border-color: color-mix(in srgb, var(--danger) 32%, var(--edge));
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-shrink: 0;
  }
  .toggle {
    display: inline-grid;
    place-items: center;
    width: 1.65rem;
    height: 1.65rem;
    padding: 0;
    border: var(--stroke) solid var(--edge);
    border-radius: var(--radius);
    background: var(--panel);
    color: var(--muted);
    cursor: pointer;
    transition:
      color var(--motion),
      border-color var(--motion),
      background-color var(--motion);
  }
  .toggle:hover {
    color: var(--ink);
    border-color: var(--rim);
    background: var(--hover);
  }
  .content {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 0.5rem;
  }
  .placeholder,
  .alert {
    display: grid;
    place-items: center;
    min-height: 10rem;
    font-size: var(--small);
    color: var(--muted);
    border: var(--stroke) dashed var(--edge);
    border-radius: var(--radius);
    padding: var(--pad);
  }
  .alert {
    color: var(--danger);
  }
  .busy {
    opacity: 0.72;
  }
  .modal {
    padding: 0;
    width: min(70rem, 94vw);
    max-height: min(88dvh, 52rem);
    border: var(--stroke) solid var(--rim);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--ink);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
    overflow: hidden;
  }
  .modal[open] {
    display: flex;
    flex-direction: column;
    margin: auto;
    inset: 0;
  }
  .modal::backdrop {
    background: var(--scrim);
    backdrop-filter: blur(4px);
  }
  .sheet {
    flex: 1;
    max-height: inherit;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    padding: 1.15rem 1.25rem;
    min-height: 0;
  }
  .zoom {
    --panel-chart-height: min(60dvh, 32rem);
    min-height: 0;
    overflow: auto;
    display: grid;
    gap: 0.85rem;
  }
  @container dashgrid (max-width: 64rem) {
    .panel {
      grid-column: span 1;
    }
    .panel[data-full="true"] {
      grid-column: 1 / -1;
    }
  }
  @container dashgrid (max-width: 44rem) {
    .panel {
      grid-column: 1 / -1;
      grid-row: span 1;
    }
  }
}
</style>
