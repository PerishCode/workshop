<script lang="ts">
import type { Channelmetric, Personprofile, Sealedsecret } from "@workshop/client";
import { Button, Card, Console, Empty, Line, Note, Pane, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Envelopeentry, Rawview } from "../mirror";
import { profilepill, secretlabel, secrettitle, secrettone } from "./status";

let {
  channel,
  activechat = "",
  paused = false,
  muted = false,
  busyid = "",
  mutebusy = false,
  envelope = [],
  focusedraw = null,
  peerprofile = null,
  senderprofile = null,
  sealedsecrets = [],
  showephemeral = false,
  ontoggle,
  onmute,
  ontoggleephemeral,
}: {
  channel?: Channelmetric;
  activechat?: string;
  paused?: boolean;
  muted?: boolean;
  busyid?: string;
  mutebusy?: boolean;
  envelope?: Envelopeentry[];
  focusedraw?: Rawview | null;
  peerprofile?: Personprofile | null;
  senderprofile?: Personprofile | null;
  sealedsecrets?: Sealedsecret[];
  showephemeral?: boolean;
  ontoggle?: (channel: Channelmetric) => void;
  onmute?: () => void;
  ontoggleephemeral?: () => void;
} = $props();
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Text kind="heading" as="span">Inspector & Safety</Text>
    <Tag tone={paused ? "danger" : "ok"}>{paused ? "Paused" : "Live"}</Tag>
  </Line>
{/snippet}

{#snippet killswitch(target: Channelmetric)}
  <Button
    size="sm"
    icon={paused ? "play" : "pause"}
    kind={paused ? "primary" : "danger"}
    label={paused ? "Resume Channel" : "Pause Outbound"}
    busy={busyid === target.id}
    onclick={() => ontoggle?.(target)}
  />
{/snippet}

{#snippet mutecard()}
  <Card compact mark={muted ? "warn" : "neutral"}>
    <Stack gap="0.35rem">
      <Text kind="label">Thread Quarantine / Mute</Text>
      <Text kind="muted">
        {muted ? "Drop-silent rule is active for this chat." : "Inbound messages from this chat pass normally."}
      </Text>
      <Button
        size="sm"
        icon={muted ? "play" : "shield"}
        kind={muted ? "secondary" : "danger"}
        label={muted ? "Unmute Thread" : "Mute / Quarantine"}
        busy={mutebusy}
        onclick={() => onmute?.()}
      />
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

{#snippet rawpanel(raw: Rawview)}
  {@render rawsecrets()}
  {#if !raw.parsed}
    <Note tone="warn">Unparseable or missing JSON payload; showing raw text.</Note>
  {/if}
  {#if raw.truncated}
    <Note tone="warn">Truncated at 64 KB cap.</Note>
  {/if}
  <Console output={raw.text} label="Raw JSON" fill />
{/snippet}

<Pane label="Raw inspector and safety controls" skin="panel" {head}>
  <Card compact mark={paused ? "danger" : "ok"}>
    <Stack gap="0.35rem">
      <Text kind="label">Channel Outbound Kill-Switch</Text>
      <Text kind="muted">
        {paused ? "Outbound delivery is paused for this channel." : "Channel outbound delivery is active."}
      </Text>
      {#if channel}
        {@render killswitch(channel)}
      {/if}
    </Stack>
  </Card>
  {#if activechat}
    {@render mutecard()}
  {/if}
  <Card compact mark={showephemeral ? "accent" : "neutral"}>
    <Stack gap="0.35rem">
      <Text kind="label">Ephemeral status</Text>
      <Text kind="muted"
        >{showephemeral ? "Ephemeral status items are visible." : "Ephemeral status items are hidden."}</Text
      >
      <Button
        size="sm"
        kind={showephemeral ? "primary" : "secondary"}
        label={showephemeral ? "Hide ephemeral status" : "Show ephemeral status"}
        onclick={() => ontoggleephemeral?.()}
      />
    </Stack>
  </Card>
  {#if peerprofile}
    {@render profilecard("Peer Profile", peerprofile)}
  {/if}
  {#if senderprofile && senderprofile.handle !== peerprofile?.handle}
    {@render profilecard("Sender Profile", senderprofile)}
  {/if}
  <Rule label="Envelope" />
  {#if envelope.length}
    {@render envelopelist()}
  {:else}
    <Text kind="muted">Select a timeline item to inspect routing metadata.</Text>
  {/if}
  <Rule label="Raw JSON" />
  {#if focusedraw}
    {@render rawpanel(focusedraw)}
  {:else}
    <Empty icon="file" title="No item selected" hint="Click any message or security alert in the timeline." />
  {/if}
</Pane>
