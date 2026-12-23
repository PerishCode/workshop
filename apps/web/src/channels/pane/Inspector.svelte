<script lang="ts">
import type {
  Channelmetric,
  Chatprofile,
  Chatprofilepatch,
  Group,
  Personprofile,
  Personupsert,
} from "@workshop/client";
import { Button, Card, Console, Line, Note, Pane, Stack, Text } from "@workshop/components";
import type { Chattype, Rawview } from "../mirror";
import Profile from "./Profile.svelte";

let {
  channel,
  groups = [],
  activechat = "",
  chattype = "group",
  title = "",
  peeropen = "",
  paused = false,
  muted = false,
  busyid = "",
  mutebusy = false,
  saving = false,
  profileerr = "",
  rawopen = false,
  focusedraw = null,
  peerprofile = null,
  chatprofile = null,
  ontoggle,
  onmute,
  onclose,
  oncloseraw,
  onsaveperson,
  onsavechat,
}: {
  channel?: Channelmetric;
  groups?: Group[];
  activechat?: string;
  chattype?: Chattype;
  title?: string;
  peeropen?: string;
  paused?: boolean;
  muted?: boolean;
  busyid?: string;
  mutebusy?: boolean;
  saving?: boolean;
  profileerr?: string;
  rawopen?: boolean;
  focusedraw?: Rawview | null;
  peerprofile?: Personprofile | null;
  chatprofile?: Chatprofile | null;
  ontoggle?: (channel: Channelmetric) => void;
  onmute?: () => void;
  onclose?: () => void;
  oncloseraw?: () => void;
  onsaveperson?: (payload: Personupsert) => void;
  onsavechat?: (payload: Chatprofilepatch) => void;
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
  <Line justify="space-between" gap="0.4rem">
    <Text kind="heading" as="span">档案</Text>
    <Button size="sm" kind="ghost" icon="close" aria="关闭档案" onclick={() => onclose?.()} />
  </Line>
{/snippet}

{#snippet rawactions()}
  {#if focusedraw}
    <Line gap="0.25rem">
      <Button
        size="sm"
        kind="ghost"
        icon={copied ? "check" : "copy"}
        label={copied ? "已复制" : "复制"}
        onclick={() => void copyraw(focusedraw.text)}
      />
      <Button size="sm" kind="ghost" icon="close" aria="关闭原始报文" onclick={() => oncloseraw?.()} />
    </Line>
  {/if}
{/snippet}

{#snippet rawsection(raw: Rawview)}
  <Stack gap="0.3rem">
    {#if !raw.parsed}
      <Note tone="warn">原始报文非标准 JSON，已按原文展示。</Note>
    {/if}
    {#if raw.truncated}
      <Note tone="warn">报文超过存储上限（64 KB），已截断。</Note>
    {/if}
    <Console output={raw.text} label="原始报文" compact status={rawactions} />
  </Stack>
{/snippet}

{#snippet mutecard()}
  <Card compact mark={muted ? "warn" : "neutral"}>
    <Line justify="space-between" gap="0.4rem">
      <Stack gap="0.15rem">
        <Text kind="label">暂停此会话自动回复</Text>
        <Text kind="muted">{muted ? "已暂停，不再自动回复该会话。" : "正常自动回复中。"}</Text>
      </Stack>
      <Button
        size="sm"
        icon={muted ? "play" : "pause"}
        kind={muted ? "secondary" : "danger"}
        label={muted ? "恢复" : "暂停"}
        busy={mutebusy}
        onclick={() => onmute?.()}
      />
    </Line>
  </Card>
{/snippet}

{#snippet stopcard(target: Channelmetric)}
  <Card compact mark={paused ? "danger" : "ok"}>
    <Line justify="space-between" gap="0.4rem">
      <Stack gap="0.15rem">
        <Text kind="label">暂停通道外发</Text>
        <Text kind="muted">{paused ? "已暂停该通道全部外发消息。" : "允许通道正常外发消息。"}</Text>
      </Stack>
      <Button
        size="sm"
        icon={paused ? "play" : "pause"}
        kind={paused ? "primary" : "danger"}
        label={paused ? "恢复" : "暂停"}
        busy={busyid === target.id}
        onclick={() => ontoggle?.(target)}
      />
    </Line>
  </Card>
{/snippet}

<Pane label="会话档案与安全开关" skin="panel" {head}>
  <Stack gap="0.65rem">
    {#if activechat}
      <Profile
        chatid={activechat}
        {chattype}
        {title}
        {peeropen}
        {peerprofile}
        {chatprofile}
        {groups}
        {saving}
        errormsg={profileerr}
        {onsaveperson}
        {onsavechat}
      />
    {/if}
    {#if rawopen && focusedraw}
      {@render rawsection(focusedraw)}
    {/if}
    <Stack gap="0.45rem">
      {#if activechat}
        {@render mutecard()}
      {/if}
      {#if channel}
        {@render stopcard(channel)}
      {/if}
    </Stack>
  </Stack>
</Pane>
