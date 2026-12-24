<script lang="ts">
import { Button, Card, Icon, Line, Meter, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Provider, Providerprobe, Quotabucket, Quotaprovider, Quotasnapshot } from "@workshop/client";
import { clock, displaylabel } from "../lib/format";
import {
  bucketlabel,
  failedprobe,
  filterquota,
  probelabel,
  providerhost,
  providericon,
  quotatone,
  resetlabel,
} from "./helpers";

let {
  quota,
  refreshing = false,
  refresh,
  providers = [],
  testprovider,
}: {
  quota: Quotasnapshot;
  refreshing?: boolean;
  refresh?: () => void;
  providers?: Provider[];
  testprovider?: (id: string) => Promise<Providerprobe>;
} = $props();

let visible = $derived(filterquota(quota));
let testing = $state<Record<string, boolean>>({});
let results = $state<Record<string, Providerprobe>>({});

async function runprobe(item: Provider) {
  if (!testprovider || testing[item.id]) return;
  testing = { ...testing, [item.id]: true };
  try {
    const res = await testprovider(item.id);
    results = { ...results, [item.id]: res };
  } catch (error) {
    results = { ...results, [item.id]: failedprobe(item, error) };
  } finally {
    testing = { ...testing, [item.id]: false };
  }
}

function keylabel(item: Provider) {
  if (item.api_key_hint) return "Key " + item.api_key_hint;
  return item.has_api_key ? "Key set" : "No key";
}

function externalmark(item: Provider, result?: Providerprobe) {
  if (result) return result.ok ? "ok" : "danger";
  return item.has_api_key ? "neutral" : "warn";
}
</script>

{#snippet action()}
  <Button
    size="sm"
    kind="ghost"
    icon="refresh"
    label="Refresh"
    track="quota-refresh"
    busy={refreshing || quota.refreshing}
    onclick={refresh}
  />
{/snippet}

{#snippet badges(provider: Quotaprovider)}
  <Line gap="0.3rem">
    {#if provider.plan}
      <Tag tone="accent">{provider.plan}</Tag>
    {/if}
    {#if provider.status !== "ok"}
      <Tag tone={provider.status === "stale" ? "warn" : "neutral"}>{provider.status}</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet bucketrow(provider: Quotaprovider, bucket: Quotabucket)}
  <Meter
    label={bucketlabel(provider, bucket)}
    value={Math.round(bucket.remaining_pct)}
    max={100}
    tone={quotatone(bucket.remaining_pct)}
  />
  {#if bucket.reset_at || bucket.detail}
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="muted">{resetlabel(bucket.reset_at)}</Text>
      {#if bucket.detail}
        <Text kind="mono">{bucket.detail}</Text>
      {/if}
    </Line>
  {/if}
{/snippet}

{#snippet providercard(provider: Quotaprovider)}
  <Card compact mark={provider.status === "ok" ? "ok" : provider.status === "stale" ? "warn" : "neutral"}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line gap="0.35rem">
        <Icon name={providericon(provider)} size={15} />
        <Text kind="heading" as="span">{displaylabel(provider.label)}</Text>
      </Line>
      {@render badges(provider)}
    </Line>
    {#each provider.buckets as bucket (bucket.id)}
      {@render bucketrow(provider, bucket)}
    {:else}
      <Text kind="muted">{provider.status === "ok" ? "No buckets reported." : "Quota unavailable."}</Text>
    {/each}
    {#if provider.error && provider.buckets.length}
      <Text kind="muted">{provider.error}</Text>
    {/if}
  </Card>
{/snippet}

{#snippet probereadout(result: Providerprobe)}
  <Line flow="fold" justify="space-between" gap="0.35rem">
    <Tag tone={result.ok ? "ok" : "danger"}>{probelabel(result)}</Tag>
    {#if result.model}
      <Text kind="mono">{result.model}</Text>
    {/if}
  </Line>
  {#if !result.ok && result.error}
    <Text kind="muted">{result.error}</Text>
  {/if}
{/snippet}

{#snippet testbtn(item: Provider)}
  {#if testprovider}
    <Button
      size="sm"
      kind="ghost"
      label="Test"
      track={"provider-test-" + item.id}
      busy={Boolean(testing[item.id])}
      onclick={() => runprobe(item)}
    />
  {/if}
{/snippet}

{#snippet externalrow(item: Provider)}
  {@const result = results[item.id]}
  <Card compact mark={externalmark(item, result)}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Line flow="fold" gap="0.35rem">
        <Icon name={item.harness === "pi" ? "pi" : "codex"} size={14} />
        <Text kind="heading" as="span">{displaylabel(item.name)}</Text>
        <Tag tone="accent">{item.wire_api}</Tag>
      </Line>
      {@render testbtn(item)}
    </Line>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="mono">{providerhost(item.base_url)}</Text>
      <Text kind="muted">{keylabel(item)}</Text>
    </Line>
    {#if result}
      {@render probereadout(result)}
    {/if}
  </Card>
{/snippet}

<Stack gap="0.6rem">
  <Rule label="Subscription Quota" {action} />
  {#each visible.providers as provider (provider.id)}
    {@render providercard(provider)}
  {:else}
    <Card compact>
      <Text kind="muted">Quota data is not available yet.</Text>
    </Card>
  {/each}
  {#if visible.refreshed_at}
    <Text kind="muted">Updated {clock(visible.refreshed_at)}</Text>
  {/if}
  {#if providers.length > 0}
    <Rule label="External API Providers" />
    {#each providers as item (item.id)}
      {@render externalrow(item)}
    {/each}
  {/if}
</Stack>
