<script lang="ts">
import { bindtelemetry } from "../../telemetry";

let {
  label,
  value = $bindable(),
  options,
  mode = "group",
}: {
  label: string;
  value?: string;
  options: Array<{ label: string; value: string; count?: number }>;
  mode?: "group" | "tabs";
} = $props();

let root = $state<HTMLDivElement>();
const emit = bindtelemetry();
let selected = $derived(options.find((option) => option.value === value)?.value ?? options[0]?.value);

function move(event: KeyboardEvent, index: number) {
  const length = options.length;
  if (!length) return;
  let target = index;
  if (event.key === "Home") target = 0;
  else if (event.key === "End") target = length - 1;
  else if (event.key === "ArrowLeft") target = (index + length - 1) % length;
  else if (event.key === "ArrowRight") target = (index + 1) % length;
  else return;
  event.preventDefault();
  value = options[target].value;
  root?.querySelectorAll<HTMLButtonElement>("button")[target]?.focus();
}
</script>

<div bind:this={root} role={mode === "tabs" ? "tablist" : "group"} aria-label={label}>
  {#each options as option, index (option.value)}
    <button
      type="button"
      role={mode === "tabs" ? "tab" : undefined}
      aria-pressed={mode === "group" ? selected === option.value : undefined}
      aria-selected={mode === "tabs" ? selected === option.value : undefined}
      tabindex={mode === "tabs" ? (selected === option.value ? 0 : -1) : undefined}
      onclick={() => {
        emit({ component: "Segment", action: "select", label, track: option.value });
        value = option.value;
      }}
      onkeydown={(event) => move(event, index)}
    >
      {option.label}{#if option.count !== undefined}
        <span>{option.count}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
@layer component {
  div {
    display: flex;
    padding: 2px;
    gap: 2px;
    height: var(--compact);
    border-radius: var(--radius);
    border: var(--stroke) solid var(--edge);
    background: var(--code);
  }
  button {
    flex: 1 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.3rem;
    border: none;
    background: transparent;
    color: var(--muted);
    padding: 0 0.48rem;
    font-size: var(--small);
    font-weight: 600;
    border-radius: max(2px, calc(var(--radius) - 2px));
    transition:
      color var(--motion),
      background-color var(--motion),
      box-shadow var(--motion);
  }
  span {
    padding: 0 0.3rem;
    border-radius: var(--pill);
    font-family: var(--mono);
    font-size: var(--small);
    background: var(--hover);
    color: inherit;
  }
  [aria-pressed="false"]:hover,
  [aria-selected="false"]:hover {
    color: var(--ink);
    background: var(--hover);
  }
  [aria-pressed="true"],
  [aria-selected="true"] {
    background: var(--surface);
    color: var(--bright);
    box-shadow:
      inset 0 1px 0 var(--sheen),
      0 0 0 1px var(--edge),
      0 1px 2px var(--shade);
  }
}
</style>
