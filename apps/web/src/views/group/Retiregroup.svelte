<script lang="ts">
import { Button, Field, Line, Modal, Stack, Text } from "@workshop/components";
import type { Group } from "@workshop/client";
import type { Store } from "../../lib/store";

let {
  group,
  store,
  open = $bindable(false),
}: {
  group: Group;
  store: Store;
  open: boolean;
} = $props();

let reason = $state("");
let busy = $state(false);

function reset() {
  reason = "";
  open = false;
}

async function confirm() {
  if (busy) return;
  busy = true;
  const ok = await store.retireGroup(group, reason);
  busy = false;
  if (ok) reset();
}
</script>

<Modal title={"Retire Group · " + group.title} bind:open={() => open, (next) => (next ? (open = true) : reset())}>
  <Stack gap="0.8rem">
    <Text>Retiring this group stops active agents and switches all views to read-only inspection.</Text>
    <Field label="Reason (optional)" placeholder="Completed / superseded" bind:value={reason} />
    <Line justify="end" gap="0.5rem">
      <Button label="Cancel" kind="ghost" onclick={reset} />
      <Button label="Retire Group" kind="danger" {busy} onclick={confirm} />
    </Line>
  </Stack>
</Modal>
