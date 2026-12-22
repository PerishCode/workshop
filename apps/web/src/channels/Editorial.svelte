<script lang="ts">
import type { Channeldraft } from "@workshop/client";
import { Button, Card, Line, Stack, Tag, Text } from "@workshop/components";
import type { Store } from "../lib/store";
import { loaddrafts } from "./service";
let { store, channelid, initial = [] }: { store?: Store; channelid: string; initial?: Channeldraft[] } = $props();
let loaded = $state<Channeldraft[] | null>(null);
let drafts = $derived(loaded ?? initial);
let busy = $state("");
async function reload() {
  loaded = await loaddrafts(store, channelid);
}
async function publish(draft: Channeldraft) {
  if (!store?.api) return;
  busy = draft.id;
  await store.api.publishChannelDraft(channelid, draft.id);
  await reload();
  busy = "";
}
async function discard(draft: Channeldraft) {
  if (!store?.api) return;
  busy = draft.id;
  await store.api.discardChannelDraft(channelid, draft.id);
  await reload();
  busy = "";
}
$effect(() => {
  if (!initial.length && store?.api) void reload();
});
</script>

<Stack gap="0.5rem">
  <Line flow="inline"><Text kind="label">Editorial Queue</Text><Tag tone="accent">{drafts.length} drafts</Tag></Line>
  {#each drafts as draft (draft.id)}
    <Card compact>
      <Stack gap="0.25rem">
        <Text kind="label">{draft.author_label}</Text>
        <Tag tone={draft.gate_verdict === "blocked" ? "danger" : "neutral"}>{draft.gate_verdict}</Tag>
        <Text>{draft.title ?? draft.markdown.slice(0, 120)}</Text>
        <Button size="sm" label="Publish" busy={busy === draft.id} onclick={() => publish(draft)} />
        <Button size="sm" label="Discard" busy={busy === draft.id} onclick={() => discard(draft)} />
      </Stack>
    </Card>
  {:else}
    <Text kind="muted">No pending drafts</Text>
  {/each}
</Stack>
