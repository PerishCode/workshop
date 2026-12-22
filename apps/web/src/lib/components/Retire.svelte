<script lang="ts">
import { Modal, Form, Field, Line, Button, Note } from "@workshop/components";
import type { Agent } from "@workshop/client";
import type { Store } from "../store";

let {
  store,
  agent = $bindable<Agent | null>(null),
}: {
  store: Store;
  agent: Agent | null;
} = $props();

let reason = $state("");
let busy = $state(false);
let open = $derived(Boolean(agent));

$effect(() => {
  if (agent) reason = "";
});

function toggle(next: boolean) {
  if (!next) agent = null;
}

async function submit() {
  if (!agent || busy) return;
  busy = true;
  const ok = await store.retire(agent, reason);
  busy = false;
  if (ok) agent = null;
}
</script>

{#snippet form()}
  <Form onsubmit={submit}>
    <Note tone="warn">
      Retiring stops any active lease and archives this session as read-only history. This cannot be undone.
    </Note>
    <Field label="Reason (optional)" placeholder="Completed batch or replaced by new worker" bind:value={reason} />
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (agent = null)} />
      <Button label="Retire" kind="danger" {busy} submit />
    </Line>
  </Form>
{/snippet}

<Modal bind:open={() => open, toggle} title={agent ? "Retire " + agent.name : "Retire Session"}>
  {#if open}
    {@render form()}
  {/if}
</Modal>
