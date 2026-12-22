<script lang="ts">
import type { Snippet } from "svelte";

let {
  label,
  action,
}: {
  label?: string;
  action?: Snippet;
} = $props();
</script>

<div role="separator" aria-label={label}>
  {#if label}
    <span class="label">{label}</span>
  {/if}
  <span class="line" aria-hidden="true"></span>
  {#if action}
    <span class="action">{@render action()}</span>
  {/if}
</div>

<style>
@layer component {
  div {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    color: var(--muted);
    font-size: var(--small);
    font-weight: 700;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    min-width: 0;
  }
  .label {
    flex: none;
  }
  .line {
    flex: 1;
    min-width: 0.75rem;
    height: var(--stroke);
    background: var(--seam);
  }
  .action {
    flex: none;
    display: inline-flex;
    align-items: center;
    text-transform: none;
    letter-spacing: normal;
  }
}
</style>
