<script lang="ts">
import Icon from "../mark/Icon.svelte";
import { Bay } from "../../bone";

let {
  label,
  value = $bindable(""),
  placeholder,
}: {
  label: string;
  value?: string;
  placeholder?: string;
} = $props();

let input: HTMLInputElement;

function clear() {
  value = "";
  input.focus();
}
</script>

<div {...Bay("line")}>
  <Icon name="search" />
  <input type="search" aria-label={label} placeholder={placeholder ?? label} bind:this={input} bind:value>
  {#if value}
    <button type="button" aria-label={"Clear " + label} onclick={clear}><Icon name="close" /></button>
  {/if}
</div>

<style>
@layer component {
  div {
    position: relative;
    color: var(--muted);
  }
  div > :global(svg) {
    position: absolute;
    left: 0.55rem;
    pointer-events: none;
  }
  input {
    padding-inline: 1.75rem;
  }
  input::-webkit-search-cancel-button {
    appearance: none;
  }
  button:hover {
    background: var(--panel);
    color: var(--ink);
  }
  button {
    position: absolute;
    right: 0.25rem;
    display: grid;
    padding: 0.25rem;
    border: 0;
    background: transparent;
    color: inherit;
  }
}
</style>
