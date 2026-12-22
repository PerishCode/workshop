<script lang="ts">
import Button from "../focus/Button.svelte";

export type Toastnote = {
  id: string;
  text: string;
  tone?: "info" | "ok" | "warn" | "danger";
  duration?: number;
};

let {
  notes,
  duration = 4000,
  ondismiss,
}: {
  notes: Toastnote[];
  duration?: number;
  ondismiss?: (id: string) => void;
} = $props();

let hidden = $state<string[]>([]);
let paused = $state(false);
let visible = $derived(notes.filter((note) => !hidden.includes(note.id)));
const timers = new Map<string, { remaining: number; started: number }>();

function dismiss(id: string) {
  timers.delete(id);
  hidden = [...hidden.filter((key) => notes.some((note) => note.id === key)), id];
  ondismiss?.(id);
}

$effect(() => {
  const active = new Set(visible.map((note) => note.id));
  for (const key of [...timers.keys()]) {
    if (!active.has(key)) timers.delete(key);
  }
  if (paused) return;
  const handles: ReturnType<typeof setTimeout>[] = [];
  const entries: Array<{ id: string; started: number }> = [];
  for (const note of visible) {
    const base = note.duration ?? duration;
    if (base <= 0) continue;
    const state = timers.get(note.id) ?? { remaining: base, started: 0 };
    const started = Date.now();
    state.started = started;
    timers.set(note.id, state);
    entries.push({ id: note.id, started });
    handles.push(setTimeout(() => dismiss(note.id), Math.max(0, state.remaining)));
  }
  return () => {
    for (const handle of handles) clearTimeout(handle);
    const now = Date.now();
    for (const item of entries) {
      const state = timers.get(item.id);
      if (state) state.remaining = Math.max(0, state.remaining - (now - item.started));
    }
  };
});
</script>

<svelte:window
  onkeydown={(event) => {
    if (event.key === "Escape" && !event.defaultPrevented && visible.length) {
      dismiss(visible[visible.length - 1].id);
    }
  }}
/>

<div
  aria-live="polite"
  role="region"
  aria-label="Notifications"
  onmouseenter={() => (paused = true)}
  onmouseleave={() => (paused = false)}
  onfocusin={() => (paused = true)}
  onfocusout={(event) => {
    const target = event.currentTarget as HTMLElement;
    if (!target.contains(event.relatedTarget as Node)) paused = false;
  }}
>
  {#each visible as note (note.id)}
    <section data-paint={note.tone ?? "info"}>
      <span>{note.text}</span>
      <Button aria="Dismiss" icon="close" size="sm" kind="ghost" onclick={() => dismiss(note.id)} />
    </section>
  {/each}
</div>

<style>
@layer component {
  div {
    position: fixed;
    inset: auto var(--pad) var(--pad) auto;
    z-index: var(--ztoast);
    display: grid;
    gap: 0.5rem;
    max-width: min(24rem, 90vw);
  }
  section {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap);
    padding: 0.5rem 0.75rem;
    font-size: var(--size);
    font-weight: 500;
    border: var(--stroke) solid color-mix(in srgb, currentColor 22%, var(--rim));
    border-inline-start: 2px solid currentColor;
    border-radius: var(--radius);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
  }
}
</style>
