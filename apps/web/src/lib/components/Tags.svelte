<script lang="ts">
import { Modal, Form, Field, Line, Button, Tag, Note } from "@workshop/components";
import type { Agent } from "@workshop/client";
import type { Store } from "../store";
import { isleader, parsetags, systags, tagsign, tagtone, usertags } from "../format";

let { store, agent, open = $bindable(false) }: { store: Store; agent: Agent; open: boolean } = $props();
let value = $state("");
let edited = $state(false);
let error = $state("");
let current = $derived(edited ? value : usertags(agent.tags).join(", "));
let preview = $derived(parsetags(current));

$effect(() => {
  if (!open) return;
  value = usertags(agent.tags).join(", ");
  edited = false;
  error = "";
});

async function submit() {
  const parsed = parsetags(current);
  if (parsed.some((item) => item.startsWith("system:"))) {
    error = "system:* tags are managed by Workshop and read-only.";
    return;
  }
  error = "";
  if (await store.tag(agent, parsed)) open = false;
}
function setvalue(next: string) {
  edited = true;
  value = next;
}
</script>

{#snippet systag(tag: string)}
  {@const icon = tagsign(tag)}
  {#if icon}
    <Tag tone={isleader(agent) ? "accent" : "neutral"} {icon} title={tag + " (read-only)"} />
  {:else}
    <Tag tone={isleader(agent) ? "accent" : "neutral"} title={tag + " (read-only)"}>{tag} (read-only)</Tag>
  {/if}
{/snippet}

{#snippet previewtag(tag: string)}
  {@const icon = tagsign(tag)}
  {#if icon}
    <Tag tone={tagtone(tag)} {icon} title={tag} />
  {:else}
    <Tag tone={tagtone(tag)}>{tag}</Tag>
  {/if}
{/snippet}

{#snippet form()}
  <Form onsubmit={submit}>
    <Line flow="fold" gap="0.4rem">
      {#each systags(agent.tags) as tag}
        {@render systag(tag)}
      {/each}
      {#each preview as tag}
        {@render previewtag(tag)}
      {/each}
    </Line>
    <Field
      label="Custom tags (comma-separated)"
      placeholder="verifier, backend, urgent"
      bind:value={() => current, setvalue}
    />
    {#if error}
      <Note tone="warn">{error}</Note>
    {/if}
    <Line justify="end">
      <Button label="Cancel" kind="ghost" onclick={() => (open = false)} />
      <Button label="Save Tags" kind="primary" submit />
    </Line>
  </Form>
{/snippet}

<Modal bind:open title={"Tags · " + agent.name}>
  {#if open}
    {@render form()}
  {/if}
</Modal>
