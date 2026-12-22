<script lang="ts">
import { Button, Field, Form, Grid, Line, Modal, Note, Pick, Segment } from "@workshop/components";
import type { Hintcadence, Hintcondition, Hintconfig } from "@workshop/client";
import { cadenceoptions, demohint } from "../../views/group/hints";
import { cadencemins, snapcadence } from "../format";
import type { Store } from "../store";

let {
  store,
  hint,
  open = $bindable(false),
}: {
  store: Store;
  hint?: Hintconfig;
  open: boolean;
} = $props();

const conditions: { value: Hintcondition; label: string }[] = [
  { value: "open_work", label: "Open work" },
  { value: "always", label: "Always" },
];

const modes = [
  { value: "on", label: "Enabled" },
  { value: "off", label: "Disabled" },
];

let enabled = $state("on");
let cadence = $state<Hintcadence>("30m");
let condition = $state<Hintcondition>("open_work");
let max = $state("3");
let message = $state("");
let error = $state("");
let busy = $state(false);

$effect(() => {
  if (!open) return;
  const source = hint ?? demohint();
  enabled = source.enabled ? "on" : "off";
  cadence = snapcadence(source.interval_mins);
  condition = source.condition;
  max = String(source.max_consecutive);
  message = source.message;
  error = "";
});

async function submit() {
  if (busy) return;
  const mins = cadencemins(cadence) ?? 30;
  const limit = Number(max.trim() || "0");
  if (!Number.isInteger(limit) || limit < 0) {
    error = "Max consecutive hints must be 0 or greater.";
    return;
  }
  if (!message.trim()) {
    error = "Hint message is required.";
    return;
  }
  error = "";
  busy = true;
  const ok = await store.updateHintConfig({
    enabled: enabled === "on",
    interval_mins: mins,
    condition,
    max_consecutive: limit,
    message: message.trim(),
  });
  busy = false;
  if (ok) open = false;
}
</script>

<Modal title="Idle Hint Settings" bind:open>
  <Form onsubmit={submit}>
    {#if error}
      <Note tone="danger">{error}</Note>
    {/if}
    <Segment label="Idle hints" options={modes} bind:value={enabled} />
    <Grid columns={2}>
      <Pick label="Cadence" options={cadenceoptions} bind:value={cadence} />
      <Pick label="Condition" options={conditions} bind:value={condition} />
    </Grid>
    <Field label="Max consecutive hints (0 = unlimited)" placeholder="3" bind:value={max} required />
    <Field label="Hint message" multiline rows={3} bind:value={message} required />
    <Line justify="end" gap="0.5rem">
      <Button label="Cancel" kind="ghost" onclick={() => (open = false)} />
      <Button label="Save" kind="primary" submit {busy} />
    </Line>
  </Form>
</Modal>
