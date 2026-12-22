<script lang="ts">
import type { Snapshot } from "@workshop/client";
import { Button, Card, Empty, Line, Stack, Tag, Text } from "@workshop/components";
import { tagsign } from "../lib/format";
import type { Store } from "../lib/store";
import Charterpanel from "../window/Charterpanel.svelte";
import { activegroups, labeltone } from "../window/charter";

let {
  store,
  data,
  opengroup,
  openharnesses,
  opentemplates,
}: {
  store?: Store;
  data: Snapshot;
  opengroup?: (id: string) => void;
  openharnesses?: () => void;
  opentemplates?: () => void;
} = $props();

let canarygroups = $derived(activegroups(data).filter((row) => (row.labels ?? []).includes("routing:light-canary")));
let residentgroups = $derived(activegroups(data).filter((row) => (row.labels ?? []).includes("resident")));
</script>

{#snippet jumpbuttons()}
  <Line flow="fold" gap="0.35rem">
    <Button
      size="sm"
      icon="terminal"
      kind="secondary"
      label="Harnesses"
      disabled={!openharnesses}
      onclick={() => openharnesses?.()}
    />
    <Button
      size="sm"
      icon="file"
      kind="secondary"
      label="Templates"
      disabled={!opentemplates}
      onclick={() => opentemplates?.()}
    />
  </Line>
{/snippet}

{#snippet quickjumps()}
  <Card compact>
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Stack gap="0.2rem">
        <Text kind="heading" as="span">Platform Configuration</Text>
        <Text kind="muted">Inspect CLI harnesses, model templates, external API providers and routing cohorts.</Text>
      </Stack>
      {@render jumpbuttons()}
    </Line>
    <Line flow="fold" gap="0.35rem">
      <Tag
        tone={labeltone("routing:light-canary")}
        icon={tagsign("routing:light-canary") ?? undefined}
        title="routing:light-canary"
      >
        {canarygroups.length} light-canary
      </Tag>
      <Tag tone={labeltone("resident")} icon={tagsign("resident") ?? undefined} title="resident">
        {residentgroups.length} resident
      </Tag>
    </Line>
  </Card>
{/snippet}

<Stack gap="0.9rem">
  {@render quickjumps()}
  {#if store}
    <Charterpanel {store} {data} {opengroup} />
  {:else}
    <Empty icon="sliders" title="Governance unavailable" hint="Connect to the workshop daemon to manage Charter." />
  {/if}
</Stack>
