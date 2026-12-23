<script lang="ts">
import { tick, type Snippet } from "svelte";
import { continuation, indent, mirror, unlist } from "../../prose/list";
import { bindtelemetry } from "../../telemetry";
let {
  value = $bindable(""),
  mode = "write",
  preview = true,
  label,
  track,
  placeholder,
  disabled = false,
  rows = 1,
  scope,
  focuskey = 0,
  top,
  left,
  right,
  onsubmit,
}: {
  value?: string;
  mode?: "write" | "preview";
  preview?: boolean;
  label: string;
  track?: string;
  placeholder?: string;
  disabled?: boolean;
  rows?: number;
  scope?: string;
  focuskey?: number;
  top?: Snippet;
  left?: Snippet;
  right?: Snippet;
  onsubmit?: () => void;
} = $props();
let area = $state<HTMLTextAreaElement>();
let composing = false;
let lastfocus = 0;
let pill = $derived(scope?.trim() ?? "");
const emit = bindtelemetry();
$effect(() => {
  if (!area || !focuskey || focuskey === lastfocus) return;
  lastfocus = focuskey;
  void tick().then(() => area?.focus());
});
function send() {
  emit({ component: "Composer", action: "submit", label, track });
  onsubmit?.();
}
function resize() {
  if (!area) return;
  area.style.height = "auto";
  const limit = Number.parseFloat(getComputedStyle(area).maxHeight);
  const next = area.scrollHeight;
  area.style.height = (Number.isFinite(limit) && limit > 0 ? Math.min(next, limit) : next) + "px";
  area.style.overflowY = next > limit ? "auto" : "hidden";
}
$effect(() => {
  void value;
  void tick().then(resize);
});
function edit(result: { value: string; cursor: number } | undefined) {
  if (!result || !area) return false;
  value = result.value;
  void tick().then(() => area?.setSelectionRange(result.cursor, result.cursor));
  return true;
}
function keydown(event: KeyboardEvent) {
  if (disabled || event.isComposing || composing || event.keyCode === 229) return;
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
    event.preventDefault();
    if (value.trim()) send();
    return;
  }
  if (event.key === "Tab") {
    const result = indent(value, area?.selectionStart ?? 0, event.shiftKey);
    if (result) {
      event.preventDefault();
      edit(result);
    }
    return;
  }
  if (
    event.key === "Backspace" &&
    !event.metaKey &&
    !event.ctrlKey &&
    !event.altKey &&
    area &&
    area.selectionStart === area.selectionEnd
  ) {
    const result = unlist(value, area.selectionStart);
    if (result) {
      event.preventDefault();
      edit(result);
      return;
    }
  }
  if (event.key !== "Enter" || event.shiftKey || event.metaKey || event.ctrlKey || event.altKey) return;
  const result = continuation(value, area?.selectionStart ?? 0);
  if (result) {
    event.preventDefault();
    edit(result);
    return;
  }
  if (value.trim()) {
    event.preventDefault();
    send();
  }
}
</script>
<div class="box" class:disabled data-mode={mode} data-preview={preview}>
  {#if top || pill}
    <div class="top">
      {#if pill}
        <span class="scope">{pill}</span>
      {/if}
      {@render top?.()}
    </div>
  {/if}
  <div class="editor">
    <pre class="mirror" aria-hidden="true">{mirror(value)} </pre>
    <textarea
      bind:this={area}
      bind:value
      aria-label={label}
      {placeholder}
      {disabled}
      {rows}
      oninput={resize}
      oncompositionstart={() => (composing = true)}
      oncompositionend={() => (composing = false)}
      onkeydown={keydown}
    ></textarea>
  </div>
  {#if left || right}
    <div class="bar">
      <div class="group">{@render left?.()}</div>
      <div class="group">{@render right?.()}<span class="hint">⌘↵ to send</span></div>
    </div>
  {/if}
</div>
<style>
@layer component {
  .box {
    display: grid;
    gap: 0.4rem;
    background: var(--surface);
    border: var(--stroke) solid var(--edge);
    border-radius: 0.7rem;
    padding: 0.7rem 0.9rem 0.55rem;
    box-shadow:
      inset 0 1px 0 var(--sheen),
      var(--lift);
  }
  .box:focus-within {
    border-color: color-mix(in srgb, var(--accent) 55%, var(--rim));
    box-shadow:
      0 0 0 2px var(--ring),
      inset 0 1px 0 var(--sheen),
      var(--lift);
  }
  .disabled {
    opacity: 0.65;
  }
  .top,
  .bar,
  .group {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .scope {
    display: inline-flex;
    align-items: center;
    padding: 0.1rem 0.45rem;
    border-radius: var(--pill);
    border: var(--stroke) solid var(--edge);
    background: var(--panel);
    color: var(--muted);
    font-family: var(--mono);
    font-size: var(--small);
    line-height: 1.35;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .bar {
    justify-content: space-between;
    padding-top: 0.4rem;
    border-top: var(--stroke) solid var(--seam);
  }
  .hint {
    color: var(--muted);
    font-size: var(--small);
  }
  .editor {
    position: relative;
    min-height: 2.6rem;
  }
  textarea,
  .mirror {
    width: 100%;
    min-height: 2.6rem;
    max-height: 12rem;
    margin: 0;
    padding: 0.1rem 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    line-height: var(--lead);
    letter-spacing: inherit;
    white-space: pre-wrap;
    overflow-wrap: break-word;
  }
  textarea {
    position: relative;
    z-index: 1;
    resize: none;
    overflow-y: hidden;
    outline: none;
  }
  .mirror {
    position: absolute;
    inset: 0;
    z-index: 0;
    color: var(--muted);
    pointer-events: none;
    opacity: 0.48;
  }
  textarea:hover,
  textarea:focus,
  textarea:focus-visible {
    border: 0;
    background: transparent;
    box-shadow: none;
    outline: none;
  }
  textarea::placeholder {
    color: var(--muted);
  }
}
</style>
