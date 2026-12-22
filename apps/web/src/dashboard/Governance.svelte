<script lang="ts">
import type { Dashboard, Snapshot, Stalledgroup } from "@workshop/client";
import { Button, Card, Empty, Line, Row, Stack, Tag, Text } from "@workshop/components";
import { tagsign } from "../lib/format";
import type { Store } from "../lib/store";
import Charterpanel from "../window/Charterpanel.svelte";
import { activegroups, labeltone } from "../window/charter";

let {
  store,
  data,
  dashboard,
  opengroup,
  openharnesses,
  opentemplates,
}: {
  store?: Store;
  data: Snapshot;
  dashboard?: Dashboard;
  opengroup?: (id: string) => void;
  openharnesses?: () => void;
  opentemplates?: () => void;
} = $props();

let canarygroups = $derived(activegroups(data).filter((row) => (row.labels ?? []).includes("routing:light-canary")));
let residentgroups = $derived(activegroups(data).filter((row) => (row.labels ?? []).includes("resident")));
let stalled = $derived(dashboard?.stalled_groups ?? []);

function stallreason(reason: string): string {
  if (reason === "silent_stall") return "Silent Stall";
  if (reason === "unescalated_blocker") return "Unescalated Blocker";
  return reason;
}

function stallidle(mins: number): string {
  const safe = Math.max(0, Math.round(mins));
  if (safe < 60) return safe + "m idle";
  const hours = Math.floor(safe / 60);
  const rest = safe % 60;
  return rest > 0 ? hours + "h " + rest + "m idle" : hours + "h idle";
}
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

{#snippet stalledtags(row: Stalledgroup)}
  <Line flow="fold" gap="0.35rem">
    <Text kind="heading" as="span">{row.group_title}</Text>
    <Tag tone="danger">{stallreason(row.reason)}</Tag>
    <Tag tone="warn">{stallidle(row.idle_mins)}</Tag>
    {#if row.last_leader_seq !== null && row.last_leader_seq !== undefined}
      <Tag>#{row.last_leader_seq}</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet stalleditem(row: Stalledgroup)}
  <Row mark="danger" onclick={opengroup ? () => opengroup(row.group_id) : undefined}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      {@render stalledtags(row)}
      {#if opengroup}
        <Tag tone="danger">Open</Tag>
      {/if}
    </Line>
    {#if row.excerpt}
      <Text kind="muted">{row.excerpt}</Text>
    {/if}
  </Row>
{/snippet}

{#snippet stalledcard()}
  <Card compact mark="danger">
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading" as="span">Stalled Ephemeral Groups</Text>
      <Tag tone="danger">{stalled.length} stalled</Tag>
    </Line>
    <Stack gap="0.35rem">
      {#each stalled as row (row.fingerprint || row.group_id)}
        {@render stalleditem(row)}
      {/each}
    </Stack>
  </Card>
{/snippet}

<Stack gap="0.9rem">
  {#if stalled.length > 0}
    {@render stalledcard()}
  {/if}
  {@render quickjumps()}
  {#if store}
    <Charterpanel {store} {data} {opengroup} />
  {:else}
    <Empty icon="sliders" title="Governance unavailable" hint="Connect to the workshop daemon to manage Charter." />
  {/if}
</Stack>
