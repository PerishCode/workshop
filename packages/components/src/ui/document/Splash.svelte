<script lang="ts">
import Brand from "../mark/Brand.svelte";

let {
  label = "Loading workspace…",
  detail,
}: {
  label?: string;
  detail?: string;
} = $props();
</script>

<section class="splash" role="status" aria-live="polite">
  <div class="core">
    <Brand size={32} />
    <div class="track" aria-hidden="true"><span class="bar"></span></div>
    <p class="label">{label}</p>
    {#if detail}
      <p class="detail">{detail}</p>
    {/if}
  </div>
</section>

<style>
@layer component {
  .splash {
    flex: 1;
    width: 100%;
    min-height: 12rem;
    display: grid;
    place-items: center;
    padding: var(--pad);
    background: var(--ground);
    color: var(--ink);
    font: var(--size) / var(--lead) var(--font);
    animation: rise var(--motion) ease-out both;
  }
  .core {
    display: grid;
    justify-items: center;
    gap: var(--gap);
    text-align: center;
    padding: 1.5rem;
    border-radius: var(--radius);
  }
  .track {
    position: relative;
    width: 8.5rem;
    height: 2px;
    border-radius: var(--pill);
    background: var(--edge);
    overflow: hidden;
  }
  .bar {
    position: absolute;
    inset: 0 auto 0 0;
    width: 42%;
    border-radius: var(--pill);
    background: var(--accent);
    animation: sweep 1.4s cubic-bezier(0.4, 0, 0.2, 1) infinite;
  }
  .label {
    margin: 0;
    font-size: var(--size);
    font-weight: 500;
    color: var(--ink);
  }
  .detail {
    margin: 0;
    font-size: var(--small);
    color: var(--muted);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(0.25rem);
    }
    to {
      opacity: 1;
      transform: translateY(0);
    }
  }
  @keyframes sweep {
    0% {
      transform: translateX(-110%);
    }
    50% {
      transform: translateX(130%);
    }
    100% {
      transform: translateX(250%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .splash {
      animation: none;
    }
    .bar {
      animation: none;
      width: 50%;
      left: 25%;
    }
  }
}
</style>
