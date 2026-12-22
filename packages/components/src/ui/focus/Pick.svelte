<script lang="ts">
import Icon from "../mark/Icon.svelte";
import { bindtelemetry } from "../../telemetry";

let {
  label,
  value = $bindable(),
  options,
  disabled,
  name,
  inline = false,
}: {
  label: string;
  value?: string;
  options: Array<{ value: string; label: string }>;
  disabled?: boolean;
  name?: string;
  inline?: boolean;
} = $props();

const id = $props.id();
const emit = bindtelemetry();
</script>

<label for={id} class:inline>
  {#if !inline}
    {label}
  {/if}
  <select
    onchange={() => emit({ component: "Pick", action: "select", label, track: value })}
    {id}
    {name}
    {disabled}
    aria-label={inline ? label : undefined}
    bind:value
  >
    {#each options as option (option.value)}
      <option value={option.value}>{option.label}</option>
    {/each}
  </select>
  <span class="arrow" aria-hidden="true"><Icon name="chevron" size={14} /></span>
</label>

<style>
@layer component {
  label {
    position: relative;
  }
  select {
    appearance: none;
    padding-right: 1.75rem;
  }
  .inline {
    display: inline-block;
    width: auto;
    min-width: 9rem;
  }
  .inline select {
    width: auto;
    min-width: 9rem;
    min-height: var(--compact);
    height: var(--compact);
  }
  .arrow {
    position: absolute;
    right: 0.6rem;
    bottom: 0.45rem;
    display: inline-flex;
    pointer-events: none;
    transform: rotate(90deg);
  }
  .inline .arrow {
    top: 50%;
    bottom: auto;
    transform: translateY(-50%) rotate(90deg);
  }
}
</style>
