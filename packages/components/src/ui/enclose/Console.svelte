<script lang="ts">
import { tick, type Snippet } from "svelte";

let {
  output,
  label = "Live output",
  status,
  compact = false,
  fill = false,
  live = false,
}: {
  output: string;
  label?: string;
  status?: Snippet;
  compact?: boolean;
  fill?: boolean;
  live?: boolean;
} = $props();
let viewport: HTMLDivElement;
let content: HTMLPreElement;

$effect(() => {
  const observer = new ResizeObserver(() => {
    viewport.tabIndex = viewport.scrollHeight > viewport.clientHeight ? 0 : -1;
  });
  observer.observe(content);
  observer.observe(viewport);
  return () => observer.disconnect();
});

$effect.pre(() => {
  if (compact || !output || !viewport) return;
  if (viewport.scrollHeight - viewport.scrollTop <= viewport.clientHeight + 24) {
    void tick().then(() => {
      if (viewport) viewport.scrollTop = viewport.scrollHeight;
    });
  }
});
</script>

<section class:fill>
  <header>
    <span class="title"><i class="dot" class:live></i>{label}</span>
    {@render status?.()}
  </header>
  <div class:compact class:fill bind:this={viewport}>
    <pre
      bind:this={content}
      role={compact ? "region" : "log"}
      aria-label={label}
    >{output || "Waiting for output…"}</pre>
  </div>
</section>

<style>
@layer component {
  section {
    border: var(--stroke) solid var(--welledge);
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--well);
    color: var(--onwell);
    box-shadow:
      inset 0 1px 0 var(--glow),
      var(--lift);
  }
  section.fill {
    display: flex;
    flex-direction: column;
    flex: 1 1 14rem;
    min-height: 12rem;
  }
  header {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    padding: 0.4rem 0.75rem;
    background: color-mix(in srgb, var(--onwell) 5%, var(--well));
    border-bottom: var(--stroke) solid var(--welledge);
    color: var(--wellmuted);
    font: 600 var(--small) / 1.4 var(--mono);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .title {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
  }
  .dot {
    width: 0.375rem;
    height: 0.375rem;
    border-radius: var(--pill);
    background: var(--wellmuted);
    opacity: 0.6;
  }
  .dot.live {
    background: var(--ok);
    opacity: 1;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--ok) 24%, transparent);
  }
  div:focus-visible {
    outline-offset: -2px;
  }
  div {
    min-height: 11rem;
    max-height: 22rem;
    overflow: auto;
    padding: 0.9rem 1rem;
    background: var(--well);
    color: var(--onwell);
  }
  div.fill {
    flex: 1;
    min-height: 0;
    max-height: none;
  }
  .compact {
    min-height: 4rem;
    max-height: 13rem;
    padding: 0.75rem 0.9rem;
  }
  pre {
    margin: 0;
    font: var(--size) / 1.55 var(--mono);
    color: var(--onwell);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
}
</style>
