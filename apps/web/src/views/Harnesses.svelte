<script lang="ts">
import { Pane, Grid, Card, Line, Stack, Text, Tag, Icon, Button, Empty, telemetryscope } from "@workshop/components";
import type { Enventry, Harnessinfo } from "@workshop/client";

let {
  harnesses = [],
  busy = false,
  reprobe,
}: {
  harnesses: Harnessinfo[];
  busy?: boolean;
  reprobe: () => void;
} = $props();
import { harnessicon, harnesslabel } from "../lib/format";
telemetryscope({ surface: "harnesses", group_id: null });
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.6rem">
    <Stack gap="0.2rem">
      <Line gap="0.5rem">
        <Text kind="title">Agent Harness CLI</Text>
        <Tag>{harnesses.length}</Tag>
      </Line>
      <Text kind="muted">Detected local coding CLIs, supported models, and active runtime sessions.</Text>
    </Stack>
    <Button size="sm" icon="refresh" label="Re-probe" {busy} onclick={reprobe} />
  </Line>
{/snippet}

{#snippet envtags(items: Enventry[])}
  <Line flow="fold" gap="0.35rem">
    {#each items as item (item.key)}
      <Tag tone={item.source === "profile" ? "accent" : "neutral"}>
        <Text kind="mono">{item.key}={item.value}</Text>
      </Tag>
    {/each}
  </Line>
{/snippet}

{#snippet profileblock(row: Harnessinfo)}
  <Stack gap="0.25rem">
    {#if row.profile_path}
      <Text kind="muted">Profile: <Text kind="mono">{row.profile_path}</Text></Text>
    {/if}
    {#if row.env?.length}
      {@render envtags(row.env)}
    {/if}
  </Stack>
{/snippet}

{#snippet card(row: Harnessinfo)}
  <Card mark={row.available ? "ok" : "danger"}>
    <Line flow="fold" justify="space-between" gap="0.5rem">
      <Line gap="0.5rem">
        <Icon name={harnessicon(row.kind)} size={18} />
        <Text kind="heading" as="span">{harnesslabel(row.kind)}</Text>
      </Line>
      <Tag tone={row.available ? "ok" : "danger"} dot>{row.available ? "Available" : "Missing"}</Tag>
    </Line>
    <Line flow="fold" gap="0.45rem">
      <Tag><Icon name="terminal" size={12} /><Text kind="mono">{row.binary}</Text></Tag>
      <Tag><Text kind="mono">{row.version ?? "uninstalled"}</Text></Tag>
      <Tag tone={row.active_agents ? "accent" : "neutral"}>
        {row.active_agents} active {row.active_agents === 1 ? "agent" : "agents"}
      </Tag>
    </Line>
    {#if row.default_model}
      <Text kind="muted">Default model: {row.default_model}</Text>
    {/if}
    <Line flow="fold" gap="0.35rem">
      {#each row.models as model}
        <Tag><Text kind="mono">{model}</Text></Tag>
      {:else}
        <Text kind="muted">No models advertised</Text>
      {/each}
    </Line>
    {#if row.profile_path || row.env?.length}
      {@render profileblock(row)}
    {/if}
  </Card>
{/snippet}

<Pane label="Harnesses" skin="ground" {head}>
  {#if harnesses.length}
    <Grid columns={2}>
      {#each harnesses as row (row.kind)}
        {@render card(row)}
      {/each}
    </Grid>
  {:else}
    <Empty icon="terminal" title="No harnesses detected" hint="Install codex or agy on PATH, then re-probe.">
      <Button label="Re-probe" icon="refresh" kind="primary" onclick={reprobe} />
    </Empty>
  {/if}
</Pane>
