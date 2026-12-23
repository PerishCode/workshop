<script lang="ts">
import { creategraph } from "@workshop/interact";
import type { Choice, Fieldstate, Priority, Schema } from "@workshop/interact";
import Brief, { type Attachment, type Provenance } from "./Brief.svelte";
import Button from "./Button.svelte";
import { bindtelemetry } from "../../telemetry";

let {
  schema,
  title,
  facts = [],
  meta,
  provenance,
  material,
  discuss = false,
  note,
  countdown,
  priority = "normal",
  initial,
  busy = false,
  error,
  submitlabel = "Confirm",
  defaultlabel,
  onopengroup,
  onmaterial,
  oncontinue,
  onadopt,
  onsubmit,
  onescalate,
  oncancel,
}: {
  schema: Schema;
  title?: string;
  facts?: string[];
  meta?: string;
  provenance?: Provenance;
  material?: Attachment;
  discuss?: boolean;
  note?: string;
  countdown?: string;
  priority?: Priority;
  initial?: Record<string, unknown>;
  busy?: boolean;
  error?: string;
  submitlabel?: string;
  defaultlabel?: string;
  onopengroup?: () => void;
  onmaterial?: (id: string) => void;
  oncontinue?: () => void;
  onadopt?: () => void;
  onsubmit?: (payload: Record<string, unknown>) => void;
  onescalate?: () => void;
  oncancel?: () => void;
} = $props();

const id = $props.id();
const emit = bindtelemetry();
let opened = Date.now();
let graph = $derived(creategraph(schema, initial));
let version = $state(0);
let touched = $state<string[]>([]);
let revealed = $state<string[]>([]);
let snap = $derived.by(() => {
  void version;
  return graph.state();
});

$effect(() => {
  opened = Date.now();
  touched = [];
  revealed = [];
  return graph.subscribe(() => version++);
});

function choices(field: Fieldstate): Choice[] {
  const prop = field.property;
  if (prop.oneOf) return prop.oneOf;
  return (prop.enum ?? []).map((item) => ({ const: item, title: String(item) }));
}

function change(field: Fieldstate, value: unknown) {
  if (!touched.includes(field.path)) touched.push(field.path);
  graph.set(field.path, value);
}

function text(field: Fieldstate, event: Event) {
  change(field, (event.currentTarget as HTMLInputElement).value);
}

function digits(field: Fieldstate, event: Event) {
  const raw = (event.currentTarget as HTMLInputElement).value;
  change(field, raw === "" ? undefined : Number(raw));
}

function flip(field: Fieldstate) {
  const at = revealed.indexOf(field.path);
  if (at < 0) revealed.push(field.path);
  else revealed.splice(at, 1);
}

function shown(field: Fieldstate) {
  const message = field.error;
  if (!message) return undefined;
  return touched.includes(field.path) || message !== "is required" ? message : undefined;
}

function label(field: Fieldstate) {
  return (field.property.title ?? field.key) + (field.required ? " *" : "");
}

function elapsed() {
  return Math.max(0, Date.now() - opened);
}

function submit(value: Record<string, unknown>) {
  emit({ component: "Interact", action: "resolve", label: title, duration_ms: elapsed() });
  onsubmit?.(value);
}

function adopt() {
  emit({ component: "Interact", action: "adopt", label: title, duration_ms: elapsed() });
  onadopt?.();
}

function escalate() {
  emit({ component: "Interact", action: "escalate", label: title, duration_ms: elapsed() });
  onescalate?.();
}

function cancel() {
  emit({ component: "Interact", action: "cancel", label: title, duration_ms: elapsed() });
  oncancel?.();
}

function proceed() {
  emit({ component: "Interact", action: "continue", label: title, duration_ms: elapsed() });
  oncontinue?.();
}

function mark(value: unknown) {
  return value === undefined ? "" : String(value);
}
</script>

{#snippet pick(field: Fieldstate, choice: Choice)}
  <button
    type="button"
    class="pick"
    aria-pressed={field.value === choice.const}
    disabled={busy}
    onclick={() => change(field, choice.const)}
  >
    <span>{choice.title}</span>
    {#if choice.description}
      <small>{choice.description}</small>
    {/if}
  </button>
{/snippet}

{#snippet picks(field: Fieldstate)}
  <div class="picks" role="group" aria-label={label(field)}>
    {#each choices(field) as choice (String(choice.const))}
      {@render pick(field, choice)}
    {/each}
  </div>
{/snippet}

{#snippet toggle(field: Fieldstate)}
  <div class="picks" role="group" aria-label={label(field)}>
    {#each [true, false] as flag (flag)}
      <button
        type="button"
        class="pick"
        aria-pressed={field.value === flag}
        disabled={busy}
        onclick={() => change(field, flag)}
      >
        {flag ? "Yes" : "No"}
      </button>
    {/each}
  </div>
{/snippet}

{#snippet secret(field: Fieldstate)}
  <div class="row">
    <input
      id={id + field.path}
      type={revealed.includes(field.path) ? "text" : "password"}
      autocomplete="off"
      value={mark(field.value)}
      maxlength={field.property.maxLength}
      disabled={busy}
      oninput={(event) => text(field, event)}
    >
    <button type="button" class="reveal" onclick={() => flip(field)}>
      {revealed.includes(field.path) ? "Hide" : "Show"}
    </button>
  </div>
  <small class="hint">Secret · masked</small>
{/snippet}

{#snippet entry(field: Fieldstate)}
  {#if field.property.enum || field.property.oneOf}
    {@render picks(field)}
  {:else if field.property.type === "boolean"}
    {@render toggle(field)}
  {:else if field.secret}
    {@render secret(field)}
  {:else if field.property.type === "string"}
    <input
      id={id + field.path}
      type="text"
      value={mark(field.value)}
      maxlength={field.property.maxLength}
      disabled={busy}
      oninput={(event) => text(field, event)}
    >
  {:else}
    <input
      id={id + field.path}
      type="number"
      value={mark(field.value)}
      min={field.property.minimum}
      max={field.property.maximum}
      step={field.property.multipleOf ?? (field.property.type === "integer" ? 1 : "any")}
      disabled={busy}
      oninput={(event) => digits(field, event)}
    >
  {/if}
{/snippet}

{#snippet group(item: Fieldstate)}
  <fieldset>
    <legend>{label(item)}</legend>
    {#each item.children ?? [] as child (child.path)}
      {@render field(child)}
    {/each}
  </fieldset>
{/snippet}

{#snippet leaf(item: Fieldstate)}
  <div class="field">
    <label for={id + item.path}>{label(item)}</label>
    {#if item.property.description}
      <small class="hint">{item.property.description}</small>
    {/if}
    {@render entry(item)}
    {#if shown(item)}
      <small class="issue" role="alert">{shown(item)}</small>
    {/if}
  </div>
{/snippet}

{#snippet field(item: Fieldstate)}
  {#if item.visible && item.property.type === "object"}
    {@render group(item)}
  {:else if item.visible}
    {@render leaf(item)}
  {/if}
{/snippet}

<article data-priority={priority} aria-busy={busy}>
  {#if title || meta || provenance || material || note || facts.length || countdown || priority !== "normal"}
    <Brief {provenance} {title} {meta} {countdown} {priority} {note} {facts} {material} {onopengroup} {onmaterial} />
  {/if}
  <div class="fields">
    {#each snap.fields as item (item.path)}
      {@render field(item)}
    {/each}
  </div>
  {#if error}
    <p class="issue" role="alert">{error}</p>
  {/if}
  <footer>
    {#if oncontinue}
      <Button
        kind={discuss ? "primary" : "secondary"}
        label="↗ Continue in Leader Session"
        track="interact-continue"
        disabled={busy}
        onclick={proceed}
      />
    {/if}
    {#if onadopt && snap.hasdefault}
      <Button label={defaultlabel ?? "Adopt default"} track="interact-adopt" {busy} onclick={adopt} />
    {/if}
    <Button
      kind={discuss && oncontinue ? "secondary" : "primary"}
      label={submitlabel}
      track="interact-resolve"
      {busy}
      disabled={busy || !snap.valid}
      onclick={() => submit(graph.payload())}
    />
    {#if onescalate}
      <Button kind="ghost" label="Escalate" track="interact-escalate" disabled={busy} onclick={escalate} />
    {/if}
    {#if oncancel}
      <Button kind="ghost" label="Cancel" track="interact-cancel" disabled={busy} onclick={cancel} />
    {/if}
  </footer>
</article>

<style>
@layer component {
  article {
    display: grid;
    gap: var(--gap);
    padding: var(--pad);
    border-radius: var(--radius);
    border: var(--stroke) solid var(--rim);
    background: var(--surface);
    color: var(--ink);
    font-size: var(--size);
  }
  article[data-priority="high"] {
    border-color: var(--warn);
  }
  article[data-priority="critical"] {
    border-color: var(--danger);
  }
  .hint {
    color: var(--muted);
    font-size: var(--small);
  }
  .issue {
    color: var(--danger);
    font-size: var(--small);
    margin: 0;
  }
  .fields,
  fieldset,
  .field {
    display: grid;
    gap: calc(var(--gap) / 2);
  }
  fieldset {
    margin: 0;
    padding: var(--gap);
    border-radius: var(--radius);
    border: var(--stroke) solid var(--edge);
  }
  legend {
    padding: 0 0.3rem;
    color: var(--muted);
    font-size: var(--small);
  }
  label {
    font-weight: 600;
  }
  .row {
    display: flex;
    gap: calc(var(--gap) / 2);
  }
  .row input {
    flex: 1;
  }
  .picks {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--gap) / 2);
  }
  .pick,
  .reveal {
    display: inline-flex;
    flex-direction: column;
    align-items: flex-start;
    padding: 0.2rem 0.6rem;
    border-radius: var(--radius);
    border: var(--stroke) solid var(--edge);
    background: var(--code);
    color: var(--ink);
    font-size: var(--size);
    transition:
      border-color var(--motion),
      background-color var(--motion);
  }
  .pick small {
    color: var(--muted);
    font-size: var(--small);
  }
  .pick:hover:enabled,
  .reveal:hover {
    background: var(--hover);
  }
  .pick[aria-pressed="true"] {
    border-color: var(--accent);
    background: var(--select);
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: calc(var(--gap) / 2);
    justify-content: flex-end;
  }
}
</style>
