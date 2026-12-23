<script lang="ts">
import type { Channelthreaditem, Group } from "@workshop/client";
import { Button, Card, Console, Fold, Icon, Line, Note, Prose, Segment, Stack, Tag, Text } from "@workshop/components";
import { datetime } from "../../lib/format";
import * as mirror from "../mirror";
import type { Foldedentry, Viewmode } from "../mirror";
import {
  actorkind,
  delegatedby,
  livelabel,
  livestatus,
  nondelegablecode,
  profilepill,
  profiletitle,
  secretlabel,
  secrettitle,
  secrettone,
  securityrule,
} from "./status";

let {
  entries = [],
  groups = [],
  focusedid = "",
  viewmode = "rendered",
  itemmodes = {},
  showephemeral = false,
  onselect,
  oninspect,
  onmode,
  ontoggleephemeral,
  opengroup,
}: {
  entries?: Foldedentry[];
  groups?: Group[];
  focusedid?: string;
  viewmode?: Viewmode;
  itemmodes?: Record<string, Viewmode>;
  showephemeral?: boolean;
  onselect?: (id: string) => void;
  oninspect?: (id: string) => void;
  onmode?: (id: string, next: string) => void;
  ontoggleephemeral?: () => void;
  opengroup?: (id: string) => void;
} = $props();

function modefor(id: string): Viewmode {
  return itemmodes[id] ?? viewmode;
}

function markfor(item: Channelthreaditem) {
  if (item.kind === "outbound") return actorkind(item) === "user" ? ("warn" as const) : ("accent" as const);
  return mirror.severitytone(item.risk_flags?.[0]?.split(":")[0]);
}
</script>

{#snippet stageitem(stage: Channelthreaditem)}
  {@const abnormal = mirror.abnormaldisposition(stage)}
  <Stack gap="0.2rem">
    <Line flow="fold" gap="0.3rem">
      <Tag>{datetime(mirror.itemtime(stage))}</Tag>
      {#if stage.payload_kind && !mirror.isnoisytag(stage.payload_kind)}
        <Tag tone="accent">{stage.payload_kind}</Tag>
      {/if}
      {#if abnormal}
        <Tag tone={abnormal.toLowerCase() === "quarantined" ? "warn" : "danger"}>{abnormal}</Tag>
      {/if}
    </Line>
    <Text kind="muted">{mirror.itemtext(stage)}</Text>
  </Stack>
{/snippet}

{#snippet rawblock(item: Channelthreaditem)}
  {@const raw = mirror.itemraw(item)}
  {#if !raw.parsed}
    <Note tone="warn">Raw payload is unparseable or missing; showing unmodified text.</Note>
  {/if}
  {#if raw.truncated}
    <Note tone="warn">Payload truncated at storage cap (64 KB).</Note>
  {/if}
  <Console output={raw.text} label="Raw JSON" compact />
{/snippet}

{#snippet stagefold(entry: Foldedentry)}
  <Fold label="Edited" badge={`${entry.stages} stages`} tone="accent">
    <Stack gap="0.35rem">
      {#each entry.history as stage (stage.id)}
        {@render stageitem(stage)}
      {/each}
    </Stack>
  </Fold>
{/snippet}

{#snippet secretcapsules(item: Channelthreaditem)}
  {#if item.sealed_secrets?.length}
    <Line flow="fold" gap="0.3rem">
      {#each item.sealed_secrets as badge, index (`${index}:${badge.key}:${badge.sha256_prefix}`)}
        <Tag mono tone={secrettone(badge)} dot={!badge.burned} title={secrettitle(badge)}>{secretlabel(badge)}</Tag>
      {/each}
    </Line>
  {/if}
{/snippet}

{#snippet entrybody(entry: Foldedentry)}
  {@render secretcapsules(entry.item)}
  {#if modefor(entry.item.id) === "raw"}
    {@render rawblock(entry.item)}
  {:else}
    <Prose text={mirror.itemtext(entry.item)} />
  {/if}
  {#if entry.stages > 1}
    {@render stagefold(entry)}
  {/if}
{/snippet}

{#snippet securitycode(code?: string | null)}
  {#if code}
    {@const high = code === nondelegablecode}
    <Tag tone={high ? "danger" : "warn"} mono={high}>{code}</Tag>
  {/if}
{/snippet}

{#snippet securitytop(item: Channelthreaditem)}
  {@const rule = securityrule(item)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.3rem">
      <Icon name="shield" size={14} />
      <Tag tone="danger" dot>{item.severity ?? "red"}</Tag>
      <Tag tone="danger">{item.event_kind ?? "security"}</Tag>
      {#if rule}
        <Tag tone="danger" mono>{`rule: ${rule}`}</Tag>
      {/if}
      {@render securitycode(item.code)}
      {#if item.source_ref}
        <Text kind="mono">{item.source_ref}</Text>
      {/if}
    </Line>
    <Line flow="fold" gap="0.3rem">
      <Segment
        label={`Mode for ${item.id}`}
        options={mirror.modeoptions}
        bind:value={() => modefor(item.id), (next) => onmode?.(item.id, next)}
      />
      <Button size="sm" label="Inspect" onclick={() => oninspect?.(item.id)} />
    </Line>
  </Line>
{/snippet}

{#snippet securitycard(entry: Foldedentry)}
  <Card
    compact
    tone="danger"
    mark="danger"
    active={focusedid === entry.item.id}
    label={`Inspect security alert ${entry.item.id}`}
    onclick={() => oninspect?.(entry.item.id)}
  >
    <Stack gap="0.35rem">
      {@render securitytop(entry.item)}
      <Text>{entry.item.summary ?? entry.item.excerpt_redacted ?? "Blocked by security policy."}</Text>
      {#if entry.item.excerpt_redacted}
        <Text kind="mono">{entry.item.excerpt_redacted}</Text>
      {/if}
      {#if modefor(entry.item.id) === "raw"}
        <Console output={mirror.itemraw(entry.item).text} label="Security raw JSON" compact />
      {/if}
    </Stack>
  </Card>
{/snippet}

{#snippet actorbadge(item: Channelthreaditem)}
  {#if item.kind === "outbound"}
    {@const kind = actorkind(item)}
    {@const principal = delegatedby(item)}
    {#if kind === "user"}
      <Tag tone="warn" dot title={principal ? `Delegated by ${principal}` : "Principal delegated user actor"}>
        Actor: User (Principal Delegated)
      </Tag>
      {#if principal}
        <Text kind="muted">{principal}</Text>
      {/if}
    {:else}
      <Tag tone="neutral">Bot</Tag>
    {/if}
  {/if}
{/snippet}

{#snippet messagetags(item: Channelthreaditem)}
  {@const abnormal = mirror.abnormaldisposition(item)}
  {@const flags = mirror.highsignalflags(item.risk_flags)}
  <Line flow="fold" gap="0.3rem">
    {@render actorbadge(item)}
    {#if abnormal}
      <Tag tone={abnormal.toLowerCase() === "quarantined" ? "warn" : "danger"}>{abnormal}</Tag>
    {/if}
    {#each flags as flag, index (`${index}:${flag}`)}
      <Tag tone={mirror.flagtone(flag)}>{flag}</Tag>
    {/each}
  </Line>
{/snippet}

{#snippet senderhead(item: Channelthreaditem)}
  {#if item.kind === "inbound"}
    {@const live = livestatus(item)}
    {@const pill = profilepill(item.sender_profile)}
    <Line flow="fold" gap="0.3rem">
      <Icon name="feishu" size={14} />
      <Text kind="label">{mirror.senderlabel(item)}</Text>
      {#if pill}
        <Tag tone="neutral" title={profiletitle(item.sender_profile) ?? undefined}>{pill}</Tag>
      {/if}
      {#if live}
        <Tag tone="accent" dot pulse>{livelabel(live)}</Tag>
      {/if}
    </Line>
  {/if}
{/snippet}

{#snippet livefold(item: Channelthreaditem)}
  {@const count = item.live_stages_count ?? item.live_stages?.length ?? 0}
  {#if item.kind === "outbound" && count > 0}
    <Fold label={`${count} stages`} badge="Live progress" tone="accent">
      {@render liveentries(item.live_stages ?? [])}
    </Fold>
  {/if}
{/snippet}

{#snippet liveentries(stages: string[])}
  <Stack gap="0.25rem">
    {#each stages as stage, index (`${index}:${stage}`)}
      <Text kind="muted">{stage}</Text>
    {/each}
  </Stack>
{/snippet}

{#snippet outboundtags(item: Channelthreaditem)}
  <Line flow="fold" gap="0.3rem">
    <Icon name={actorkind(item) === "user" ? "seat" : "codex"} size={14} />
    {@render messagetags(item)}
  </Line>
{/snippet}

{#snippet messagehead(item: Channelthreaditem)}
  <Line flow="fold" justify="space-between" gap="0.35rem">
    <Stack gap="0.2rem">
      {@render senderhead(item)}
      {#if item.kind === "outbound"}
        {@render outboundtags(item)}
      {:else}
        {@render messagetags(item)}
      {/if}
    </Stack>
    <Line flow="fold" gap="0.3rem">
      <Text kind="muted">{datetime(mirror.itemtime(item))}</Text>
      {@render livefold(item)}
      <Button
        size="sm"
        kind="secondary"
        label={modefor(item.id) === "raw" ? "Rendered" : "Raw"}
        onclick={() => onmode?.(item.id, modefor(item.id) === "raw" ? "rendered" : "raw")}
      />
    </Line>
  </Line>
{/snippet}

{#snippet dispatchchip(item: Channelthreaditem)}
  {#if item.dispatch_group_id}
    <Button
      size="sm"
      kind="secondary"
      icon="compass"
      label={`↗ Dispatch -> ${mirror.grouplabel(item.dispatch_group_id, item.dispatch_group_title, groups)}`}
      onclick={() => opengroup?.(item.dispatch_group_id!)}
    />
  {/if}
{/snippet}

{#snippet messagecard(entry: Foldedentry)}
  <Card
    compact
    active={focusedid === entry.item.id}
    mark={markfor(entry.item)}
    label={`Select message ${entry.item.id}`}
    onclick={() => onselect?.(entry.item.id)}
  >
    <Stack gap="0.4rem">
      {@render messagehead(entry.item)}
      {@render entrybody(entry)}
      {@render dispatchchip(entry.item)}
    </Stack>
  </Card>
{/snippet}

<Stack gap="0.5rem">
  {#if ontoggleephemeral}
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="muted">Include temporary 'in progress' status cards in the timeline</Text>
      <Button
        size="sm"
        kind={showephemeral ? "primary" : "ghost"}
        label={showephemeral ? "Hide progress cards" : "Show progress cards"}
        onclick={ontoggleephemeral}
      />
    </Line>
  {/if}
  {#each entries as entry (entry.key)}
    {#if entry.item.kind === "security"}
      {@render securitycard(entry)}
    {:else}
      {@render messagecard(entry)}
    {/if}
  {/each}
</Stack>
