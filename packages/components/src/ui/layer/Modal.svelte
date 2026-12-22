<script lang="ts">
import type { Snippet } from "svelte";
import Button from "../focus/Button.svelte";
import { Skin } from "../../bone";

let {
  open = $bindable(false),
  title,
  dismiss = true,
  size = "md",
  footer,
  children,
}: {
  open?: boolean;
  title: string;
  dismiss?: boolean;
  size?: "sm" | "md" | "lg";
  footer?: Snippet;
  children: Snippet;
} = $props();

const id = $props.id();
let dialog: HTMLDialogElement;

$effect(() => {
  if (!dialog) return;
  if (open && !dialog.open) dialog.showModal();
  else if (!open && dialog.open) dialog.close();
});

function close() {
  if (dismiss && open) open = false;
}
</script>

<dialog
  bind:this={dialog}
  aria-labelledby={id}
  data-size={size}
  {...Skin("surface")}
  oncancel={(event) => {
    event.preventDefault();
    close();
  }}
  onkeydown={(event) => {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      close();
    }
  }}
  onpointerdown={(event) => {
    if (event.target === dialog && dismiss) {
      event.preventDefault();
      close();
    }
  }}
>
  <section>
    <header>
      <h2 {id}>{title}</h2>
      {#if dismiss}
        <Button aria="Close" icon="close" size="sm" kind="ghost" onclick={close} />
      {/if}
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}
      <footer>{@render footer()}</footer>
    {/if}
  </section>
</dialog>

<style>
@layer component {
  dialog {
    padding: 0;
    width: min(34rem, 92vw);
    max-height: min(86dvh, 48rem);
    border: var(--stroke) solid var(--rim);
    border-radius: var(--radius);
    box-shadow:
      inset 0 1px 0 var(--glint),
      var(--shadow);
    overflow: hidden;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog[data-size="sm"] {
    width: min(26rem, 92vw);
  }
  dialog[data-size="lg"] {
    width: min(50rem, 92vw);
  }
  dialog::backdrop {
    background: var(--scrim);
    backdrop-filter: blur(4px);
  }
  section {
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: inherit;
  }
  header {
    flex: none;
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 0.7rem 0.9rem;
    border-bottom: var(--stroke) solid var(--seam);
    background: var(--deck);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0.9rem;
    display: grid;
    gap: var(--gap);
    align-content: start;
  }
  footer {
    flex: none;
    display: flex;
    justify-content: flex-end;
    gap: var(--gap);
    padding: 0.7rem 0.9rem;
    border-top: var(--stroke) solid var(--seam);
    background: var(--deck);
  }
  h2 {
    margin: 0;
    font-size: 0.98rem;
    font-family: var(--display);
    font-weight: 600;
  }
}
</style>
