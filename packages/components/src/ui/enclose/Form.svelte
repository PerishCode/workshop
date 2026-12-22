<script lang="ts">
import type { Snippet } from "svelte";
import { tick } from "svelte";
import { Bay } from "../../bone";

let {
  busy = false,
  onsubmit,
  children,
}: {
  busy?: boolean;
  onsubmit: (event: SubmitEvent) => unknown;
  children: Snippet;
} = $props();

let pending = $state(false);

async function submit(event: SubmitEvent) {
  event.preventDefault();
  if (busy || pending) return;
  const form = event.currentTarget as HTMLFormElement;
  pending = true;
  try {
    if (form.reportValidity()) await onsubmit(event);
  } finally {
    await tick();
    form.querySelector<HTMLElement>('[aria-invalid="true"]:not(:disabled)')?.focus();
    pending = false;
  }
}
</script>

<form {...Bay("stack")} novalidate aria-busy={busy || pending} onsubmit={submit}>
  {@render children()}
</form>
