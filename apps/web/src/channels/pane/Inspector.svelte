<script lang="ts">
import type { Channelmetric, Channelthreaditem, Group, Personprofile, Sealedsecret } from "@workshop/client";
import { Button, Card, Console, Fold, Line, Note, Pane, Stack, Tag, Text } from "@workshop/components";
import { datetime } from "../../lib/format";
import { grouplabel, itemtime, type Envelopeentry, type Rawview } from "../mirror";
import {
  actorkind,
  delegatedby,
  directionlabel,
  outcomelabel,
  outcometone,
  profilepill,
  secretlabel,
  secrettitle,
  secrettone,
} from "./status";

let {
  channel,
  groups = [],
  activechat = "",
  paused = false,
  muted = false,
  busyid = "",
  mutebusy = false,
  envelope = [],
  focuseditem = null,
  focusedraw = null,
  peerprofile = null,
  senderprofile = null,
  sealedsecrets = [],
  debugopen = $bindable(false),
  ontoggle,
  onmute,
  opengroup,
}: {
  channel?: Channelmetric;
  groups?: Group[];
  activechat?: string;
  paused?: boolean;
  muted?: boolean;
  busyid?: string;
  mutebusy?: boolean;
  envelope?: Envelopeentry[];
  focuseditem?: Channelthreaditem | null;
  focusedraw?: Rawview | null;
  peerprofile?: Personprofile | null;
  senderprofile?: Personprofile | null;
  sealedsecrets?: Sealedsecret[];
  debugopen?: boolean;
  ontoggle?: (channel: Channelmetric) => void;
  onmute?: () => void;
  opengroup?: (id: string) => void;
} = $props();

let copied = $state(false);

async function copyraw(text: string) {
  try {
    await navigator.clipboard?.writeText(text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  } catch {
    copied = false;
  }
}
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Text kind="heading" as="span">Inspector</Text>
    <Tag tone={paused ? "danger" : "ok"}>{paused ? "Paused" : "Active"}</Tag>
  </Line>
{/snippet}

{#snippet profilehead(label: string, pill: string | null)}
  <Line flow="fold" justify="space-between" gap="0.3rem">
    <Text kind="label">{label}</Text>
    {#if pill}
      <Tag tone="neutral">{pill}</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet profiledomains(domains: string[])}
  {#if domains.length}
    <Line flow="fold" gap="0.25rem">
      {#each domains as domain (domain)}
        <Tag tone="accent">{domain}</Tag>
      {/each}
    </Line>
  {/if}
{/snippet}

{#snippet profilecard(label: string, profile: Personprofile)}
  {@const pill = profilepill(profile)}
  {@const domains = (profile.domains ?? []).map((item) => item.trim()).filter(Boolean)}
  <Card compact mark="accent">
    <Stack gap="0.3rem">
      {@render profilehead(label, pill)}
      <Line flow="fold" gap="0.35rem">
        <Text kind="heading" as="span">{profile.name}</Text>
        <Text kind="mono">{profile.handle.startsWith("@") ? profile.handle : `@${profile.handle}`}</Text>
      </Line>
      {@render profiledomains(domains)}
      {#if profile.collaboration_scope}
        <Text kind="muted">{profile.collaboration_scope}</Text>
      {/if}
    </Stack>
  </Card>
{/snippet}

{#snippet rawsecrets()}
  {#if sealedsecrets.length}
    <Line flow="fold" gap="0.3rem">
      {#each sealedsecrets as badge, index (`${index}:${badge.key}:${badge.sha256_prefix}`)}
        <Tag mono tone={secrettone(badge)} dot={!badge.burned} title={secrettitle(badge)}>{secretlabel(badge)}</Tag>
      {/each}
    </Line>
  {/if}
{/snippet}

{#snippet summarytop(item: Channelthreaditem, stamp: string)}
  <Line flow="fold" justify="space-between" gap="0.3rem">
    <Tag tone={item.kind === "security" ? "danger" : item.kind === "outbound" ? "accent" : "ok"}>
      {directionlabel(item)}
    </Tag>
    {#if stamp}
      <Text kind="muted">{stamp}</Text>
    {/if}
  </Line>
{/snippet}

{#snippet dispatchlink(item: Channelthreaditem)}
  {#if item.dispatch_group_id}
    <Button
      size="sm"
      kind="secondary"
      icon="compass"
      label="Open Specialist Group ↗"
      aria={`Open Specialist Group ${grouplabel(item.dispatch_group_id, item.dispatch_group_title, groups)}`}
      onclick={() => opengroup?.(item.dispatch_group_id!)}
    />
  {/if}
{/snippet}

{#snippet summarycard(item: Channelthreaditem)}
  {@const tone = outcometone(item)}
  {@const principal = item.kind === "outbound" && actorkind(item) === "user" ? delegatedby(item) : null}
  {@const stamp = datetime(itemtime(item))}
  <Card compact mark={tone}>
    <Stack gap="0.35rem">
      {@render summarytop(item, stamp)}
      {#if principal}
        <Text kind="muted">Delegated by {principal}</Text>
      {/if}
      <Line flow="fold" gap="0.3rem">
        <Tag {tone}>{outcomelabel(item)}</Tag>
      </Line>
      {#if item.summary}
        <Text kind="muted">{item.summary}</Text>
      {/if}
      {@render rawsecrets()}
      {@render dispatchlink(item)}
    </Stack>
  </Card>
{/snippet}

{#snippet mutecard()}
  <Card compact mark={muted ? "warn" : "neutral"}>
    <Stack gap="0.35rem">
      <Text kind="label">Mute this chat</Text>
      <Text kind="muted">
        {muted ? "Muted — incoming messages in this chat are ignored." : "Bot replies normally in this chat."}
      </Text>
      <Button
        size="sm"
        icon={muted ? "play" : "shield"}
        kind={muted ? "secondary" : "danger"}
        label={muted ? "Unmute chat" : "Mute chat"}
        busy={mutebusy}
        onclick={() => onmute?.()}
      />
    </Stack>
  </Card>
{/snippet}

{#snippet killswitch(target: Channelmetric)}
  <Button
    size="sm"
    icon={paused ? "play" : "pause"}
    kind={paused ? "primary" : "danger"}
    label={paused ? "Resume replies" : "Stop all replies"}
    busy={busyid === target.id}
    onclick={() => ontoggle?.(target)}
  />
{/snippet}

{#snippet stopcard()}
  {@const stophint = paused
    ? "All outgoing replies from this bot are paused."
    : "Applies to all chats on this bot. Click to stop all outgoing replies immediately."}
  <Card compact mark={paused ? "danger" : "ok"}>
    <Stack gap="0.35rem">
      <Text kind="label">Emergency stop bot</Text>
      <Text kind="muted">{stophint}</Text>
      {#if channel}
        {@render killswitch(channel)}
      {/if}
    </Stack>
  </Card>
{/snippet}

{#snippet envelopelist()}
  <Stack gap="0.25rem">
    {#each envelope as row (row.label)}
      <Line flow="fold" justify="space-between" gap="0.35rem">
        <Text kind="label">{row.label}</Text>
        <Text kind="mono">{row.value}</Text>
      </Line>
    {/each}
  </Stack>
{/snippet}

{#snippet rawcopy()}
  {#if focusedraw}
    <Button
      size="sm"
      kind="ghost"
      icon={copied ? "check" : "copy"}
      label={copied ? "Copied" : "Copy"}
      onclick={() => void copyraw(focusedraw.text)}
    />
  {/if}
{/snippet}

{#snippet rawpanel(raw: Rawview)}
  {#if !raw.parsed}
    <Note tone="warn">Unparseable or missing JSON payload; showing raw text.</Note>
  {/if}
  {#if raw.truncated}
    <Note tone="warn">Truncated at 64 KB cap.</Note>
  {/if}
  <Console output={raw.text} label="Raw JSON" compact status={rawcopy} />
{/snippet}

{#snippet debugpanel()}
  {#if envelope.length}
    {@render envelopelist()}
  {/if}
  {#if focusedraw}
    {@render rawpanel(focusedraw)}
  {:else if !envelope.length}
    <Text kind="muted">Select any message to inspect details.</Text>
  {/if}
{/snippet}

<Pane label="Channel inspector and controls" skin="panel" {head}>
  {#if peerprofile}
    {@render profilecard("Peer Profile", peerprofile)}
  {/if}
  {#if senderprofile && senderprofile.handle !== peerprofile?.handle}
    {@render profilecard("Sender Profile", senderprofile)}
  {/if}
  {#if focuseditem}
    {@render summarycard(focuseditem)}
  {:else}
    <Text kind="muted">Select any message to inspect details.</Text>
  {/if}
  {#if activechat}
    {@render mutecard()}
  {/if}
  {@render stopcard()}
  <Fold label="Technical details (Raw JSON)" bind:open={debugopen}> {@render debugpanel()} </Fold>
</Pane>
