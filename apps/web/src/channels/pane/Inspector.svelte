<script lang="ts">
import type { Channelmetric } from "@workshop/client";
import { Button, Card, Console, Empty, Line, Note, Pane, Rule, Stack, Tag, Text } from "@workshop/components";
import type { Envelopeentry, Rawview } from "../mirror";

let {
  channel,
  activechat = "",
  paused = false,
  muted = false,
  busyid = "",
  mutebusy = false,
  envelope = [],
  focusedraw = null,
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

{#snippet rawpanel(raw: Rawview)}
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
