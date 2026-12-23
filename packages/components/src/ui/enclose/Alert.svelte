<script lang="ts">
import Icon from "../mark/Icon.svelte";
import Text from "../mark/Text.svelte";

type Item = { id: string; text: string; sent_at: string };

let {
  items,
  count,
  steps,
  latest,
  first,
  last,
  pending = false,
  strong = false,
}: {
  items: Item[];
  count: number;
  steps: number[];
  latest: Item;
  first: string;
  last: string;
  pending?: boolean;
  strong?: boolean;
} = $props();
let expanded = $state(false);
const stamp = (value: string) => new Date(value).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
</script>

<article class:strong role="status" aria-live={pending ? "polite" : "off"}>
  <div class="head">
    <span class="title"><Icon name="shield" size={15} /><strong>Step Guard</strong></span>
    {#if count > 1}
      <span class="count">×{count}</span>
    {/if}
    {#if steps.length}
      <span class="steps">step {steps.join(" → ")}</span>
    {/if}
    <span class="time">{count > 1 ? stamp(first) + "–" + stamp(last) : stamp(latest.sent_at)}</span>
    {#if count > 1}
      <button
        class:expanded
        type="button"
        aria-expanded={expanded}
        aria-label={expanded ? "Collapse guard history" : "Expand guard history"}
        onclick={() => (expanded = !expanded)}
      >
        <Icon name="plus" size={13} />
      </button>
    {/if}
  </div>
  <Text>{latest.text}</Text>
  {#if expanded}
    <div class="history">
      {#each items as item, index (item.id)}
        <div class="row">{steps[index] ? "step " + steps[index] : "guard"} · {stamp(item.sent_at)} · {item.text}</div>
      {/each}
    </div>
  {/if}
</article>

<style>
@layer component {
  article {
    display: grid;
    gap: 0.35rem;
    padding: 0.55rem 0.7rem 0.6rem 0.8rem;
    border: var(--stroke) solid color-mix(in srgb, var(--warn) 42%, var(--edge));
    border-inline-start: 3px solid var(--warn);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--warn) 10%, var(--surface));
    color: var(--ink);
    min-width: 0;
  }
  article.strong {
    box-shadow:
      inset 0 1px 0 var(--sheen),
      var(--lift);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 0.42rem;
    min-width: 0;
  }
  .title {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--warn);
    white-space: nowrap;
  }
  .count,
  .steps {
    padding: 0.08em 0.42em;
    border-radius: var(--pill);
    border: var(--stroke) solid color-mix(in srgb, var(--warn) 42%, var(--edge));
    background: color-mix(in srgb, var(--warn) 14%, var(--surface));
    color: var(--warn);
    font-family: var(--mono);
    font-size: var(--small);
    white-space: nowrap;
  }
  .steps {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .time {
    margin-inline-start: auto;
    color: var(--muted);
    font: var(--small) var(--mono);
    white-space: nowrap;
  }
  button {
    display: inline-grid;
    place-items: center;
    padding: 0.2rem;
    border: 0;
    border-radius: var(--radius);
    color: var(--muted);
    background: transparent;
    cursor: pointer;
  }
  button:hover {
    color: var(--ink);
    background: var(--hover);
  }
  .history {
    display: grid;
    gap: 0.3rem;
    padding-block-start: 0.25rem;
    border-block-start: var(--stroke) solid var(--edge);
  }
  .row {
    display: grid;
    gap: 0.08rem;
    font-size: var(--small);
  }
  button.expanded :global(svg) {
    transform: rotate(45deg);
  }
  @media (max-width: 42rem) {
    .steps {
      max-width: 8rem;
    }
    .time {
      display: none;
    }
  }
}
</style>
