<script lang="ts">
import type { Snippet } from "svelte";
import type { Sign } from "@workshop/icon";
import Icon from "./Icon.svelte";
import Text from "./Text.svelte";

let { icon, title, hint, children }: { icon: Sign; title: string; hint: string; children?: Snippet } = $props();
</script>

<section>
  <span><Icon name={icon} size={20} /></span>
  <Text kind="heading">{title}</Text>
  <Text kind="muted">{hint}</Text>
  {#if children}
    <div>{@render children()}</div>
  {/if}
</section>

<style>
@layer component {
  section {
    border: var(--stroke) dashed var(--rim);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--surface) 64%, transparent);
    box-shadow: inset 0 1px 0 var(--glow);
    display: grid;
    justify-items: center;
    text-align: center;
    gap: 0.4rem;
    padding: 2.35rem 1.5rem;
  }
  span {
    display: grid;
    place-items: center;
    width: 2.5rem;
    height: 2.5rem;
    background: var(--panel);
    border: var(--stroke) solid var(--edge);
    box-shadow:
      inset 0 1px 0 var(--sheen),
      var(--lift);
    color: var(--accent);
    border-radius: var(--pill);
    margin-bottom: 0.25rem;
  }
  div {
    margin-top: 0.45rem;
  }
}
</style>
