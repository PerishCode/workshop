<script lang="ts">
let {
  value,
  max = 100,
  label,
  format = String,
  tone = "accent",
}: {
  value: number;
  max?: number;
  label: string;
  format?: (value: number) => string;
  tone?: "accent" | "ok" | "warn" | "danger";
} = $props();

let limit = $derived(Math.max(1, max));
let amount = $derived(Math.min(Math.max(0, value), limit));
</script>

<span role="meter" aria-label={label} aria-valuemin="0" aria-valuemax={limit} aria-valuenow={amount} data-tone={tone}>
  <span>{label}</span>
  <strong>{format(value)} / {format(max)}</strong>
  <span class="track"><span style:width={(amount / limit) * 100 + "%"}></span></span>
</span>

<style>
@layer component {
  [role="meter"] {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.3rem;
    color: var(--muted);
    font-size: 0.72rem;
  }
  strong {
    font-family: var(--mono);
    color: var(--ink);
    font-weight: 600;
  }
  .track {
    grid-column: 1 / -1;
    background: var(--edge);
    height: 0.25rem;
    border-radius: var(--pill);
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width var(--motion);
  }
  [data-tone="ok"] .track span {
    background: var(--ok);
  }
  [data-tone="warn"] .track span {
    background: var(--warn);
  }
  [data-tone="danger"] .track span {
    background: var(--danger);
  }
}
</style>
