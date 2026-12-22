<script lang="ts">
import type { Daemonstatus } from "@workshop/client";
import { Band, Button, Line, Note, Tag, Text } from "@workshop/components";
import type { Upgrademode } from "@/lib/store";

let {
  daemon,
  busy = false,
  stale = false,
  upgrade,
  cancel,
  reload,
}: {
  daemon?: Daemonstatus;
  busy?: boolean;
  stale?: boolean;
  upgrade: (mode?: Upgrademode) => void;
  cancel?: () => void;
  reload?: () => void;
} = $props();

let active = $derived(
  Boolean(daemon && (daemon.binary_changed || daemon.upgrade_available || daemon.upgrade_state !== "idle")),
);
let degraded = $derived(daemon?.status === "degraded");
let visible = $derived(Boolean(active || stale || degraded));
let tone = $derived<"warn" | "accent" | "ok">(picktone(daemon, active));

function picktone(item: Daemonstatus | undefined, pending: boolean): "warn" | "accent" | "ok" {
  if (item?.status === "degraded") return "warn";
  if (item?.upgrade_state === "draining" || item?.upgrade_state === "queued") return "warn";
  if (item?.upgrade_state === "restarting") return "accent";
  if (pending) return item?.upgrade_error ? "warn" : "accent";
  return "ok";
}

function hot(item: Daemonstatus) {
  return Boolean(item.hot_upgrade_ready);
}

function summary(item: Daemonstatus) {
  if (hot(item)) {
    const note = "ready for hot upgrade (active sessions stay uninterrupted).";
    if (item.binary_changed && item.web_changed) return `New workshopd and web builds ${note}`;
    if (item.binary_changed) return `New workshopd build ${note}`;
    return `New build ${note}`;
  }
  if (item.binary_changed && item.web_changed) return "New workshopd and web builds ready for in-place upgrade.";
  if (item.binary_changed) return "New workshopd build ready for in-place upgrade.";
  return "New build ready for in-place upgrade.";
}

function progress(item: Daemonstatus) {
  if (hot(item))
    return "Hot upgrade in progress; active sessions stay uninterrupted and this view will refresh once reconnected.";
  return "workshopd is restarting in place and resuming sessions; this view will refresh once reconnected.";
}

function agents(item: Daemonstatus) {
  if (item.busy_agents <= 0) return "";
  const unit = item.busy_agents === 1 ? "agent" : "agents";
  if (item.busy_names.length > 0) {
    return `${item.busy_agents} active ${unit} (${item.busy_names.join(", ")}).`;
  }
  return `${item.busy_agents} active ${unit}.`;
}
</script>

{#snippet restarting(item: Daemonstatus)}
  <Line flow="fold" justify="space-between">
    <Line flow="fold">
      <Tag tone="accent" dot pulse>Restarting</Tag>
      <Text>{progress(item)}</Text>
    </Line>
    {#if item.web_changed}
      <Text kind="muted">Web assets changed; a reload prompt will appear after restart.</Text>
    {/if}
  </Line>
{/snippet}

{#snippet queued(item: Daemonstatus)}
  <Line flow="fold" justify="space-between">
    <Line flow="fold">
      <Tag tone="warn" dot pulse>Queued</Tag>
      <Text>Queued to restart automatically once active agents finish… {agents(item)}</Text>
    </Line>
    <Line>
      {#if hot(item)}
        <Button label="Hot Upgrade Now" kind="primary" size="sm" {busy} onclick={() => upgrade("hot")} />
      {/if}
      {#if cancel}
        <Button label="Cancel" kind="secondary" size="sm" disabled={busy} onclick={() => cancel()} />
      {/if}
      <Button label="Force Restart" kind="danger" size="sm" disabled={busy} onclick={() => upgrade("force")} />
    </Line>
  </Line>
{/snippet}

{#snippet draining(item: Daemonstatus)}
  <Line flow="fold" justify="space-between">
    <Line flow="fold">
      <Tag tone="warn" dot pulse>Draining</Tag>
      <Text>Waiting for active agents to finish their turns before restarting… {agents(item)}</Text>
    </Line>
    <Line>
      {#if cancel}
        <Button label="Cancel" kind="secondary" size="sm" disabled={busy} onclick={() => cancel()} />
      {/if}
      <Button label="Force Restart" kind="danger" size="sm" disabled={busy} onclick={() => upgrade("force")} />
    </Line>
  </Line>
{/snippet}

{#snippet actions(item: Daemonstatus)}
  <Line>
    {#if hot(item)}
      <Button label="Hot Upgrade" kind="primary" size="sm" {busy} onclick={() => upgrade("hot")} />
    {:else if item.busy_agents > 0}
      <Button label="Upgrade When Idle" kind="primary" size="sm" {busy} onclick={() => upgrade("idle")} />
      <Button label="Graceful Upgrade" kind="secondary" size="sm" disabled={busy} onclick={() => upgrade("graceful")} />
    {:else}
      <Button label="Graceful Upgrade" kind="primary" size="sm" {busy} onclick={() => upgrade("graceful")} />
    {/if}
    <Button label="Force Upgrade" kind="secondary" size="sm" disabled={busy} onclick={() => upgrade("force")} />
  </Line>
{/snippet}

{#snippet ready(item: Daemonstatus)}
  <Line flow="fold" justify="space-between">
    <Line flow="fold">
      <Tag tone={item.upgrade_error ? "warn" : "accent"} dot
        >{hot(item) && !item.upgrade_error ? "Hot Upgrade" : "Upgrade"}</Tag
      >
      <Text>{summary(item)} {agents(item)}</Text>
      {#if item.upgrade_error}
        <Text kind="muted">Last drain failed: {item.upgrade_error}</Text>
      {/if}
    </Line>
    {@render actions(item)}
  </Line>
{/snippet}

{#snippet updated()}
  <Line flow="fold" justify="space-between">
    <Line flow="fold">
      <Tag tone="ok" dot>Web Updated</Tag>
      <Text>New web bundle is live on disk. Reload to load the latest interface without restarting workshopd.</Text>
    </Line>
    <Button label="Reload" kind="primary" size="sm" onclick={() => reload?.()} />
  </Line>
{/snippet}

{#snippet reconnecting()}
  <Line flow="fold" justify="space-between">
    <Line flow="fold">
      <Tag tone="warn" dot pulse>Degraded</Tag>
      <Text>Runtime host connection is degraded; reconnecting automatically.</Text>
    </Line>
  </Line>
{/snippet}

{#if visible}
  <Band skin="panel" {tone} compact>
    <Note {tone}>
      {#if degraded}
        {@render reconnecting()}
      {/if}
      {#if daemon && active && daemon.upgrade_state === "restarting"}
        {@render restarting(daemon)}
      {:else if daemon && active && daemon.upgrade_state === "queued"}
        {@render queued(daemon)}
      {:else if daemon && active && daemon.upgrade_state === "draining"}
        {@render draining(daemon)}
      {:else if daemon && active}
        {@render ready(daemon)}
      {:else if stale}
        {@render updated()}
      {/if}
    </Note>
  </Band>
{/if}
