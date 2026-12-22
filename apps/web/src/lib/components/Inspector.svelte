<script lang="ts">
import { Pane, Line, Stack, Button, Text, Segment } from "@workshop/components";
import type { Agent, Snapshot } from "@workshop/client";
import type { Drill, Panel } from "../store";
import Session from "../../views/inspector/Session.svelte";
import Detail from "../../views/inspector/Detail.svelte";
import Tasks from "../../views/inspector/Tasks.svelte";
import Materials from "../../views/inspector/Materials.svelte";
import Workspace from "../../views/inspector/Workspace.svelte";

let {
  store,
  detail,
  data,
  surface,
  agent,
  grouptab = $bindable("tasks"),
  agenttab = $bindable("session"),
  drill = $bindable<Drill | null>(null),
  close,
}: Panel & {
  data: Snapshot;
  surface: string;
  agent?: Agent;
  grouptab?: string;
  agenttab?: string;
  drill?: Drill | null;
  close: () => void;
} = $props();

const groupoptions = [
  { value: "tasks", label: "Tasks" },
  { value: "materials", label: "Materials" },
  { value: "workspace", label: "Files" },
];

const agentoptions = [
  { value: "session", label: "Session" },
  { value: "usage", label: "Usage" },
  { value: "tasks", label: "Tasks" },
];

let drilltitle = $derived.by(() => {
  const current = drill;
  if (!current) return "";
  if (current.kind === "post") {
    const post = detail.posts.find((row) => row.id === current.id);
    return post ? "Message #" + post.seq : "Message";
  }
  if (current.kind === "turn") return "Turn Detail";
  const file = detail.materials.find((row) => row.id === current.id);
  return file ? file.name : "Material";
});

function inspect(target: Drill) {
  drill = target;
}
</script>

{#snippet titlebar()}
  {#if drill}
    <Line gap="0.3rem">
      <Button size="sm" kind="ghost" icon="back" label="Back" onclick={() => (drill = null)} />
      <Text kind="label">{drilltitle}</Text>
    </Line>
  {:else}
    <Text kind="label">{surface === "agent" && agent ? agent.name : "Group Inspector"}</Text>
  {/if}
{/snippet}

{#snippet head()}
  <Stack gap="0.55rem">
    <Line justify="space-between" gap="0.4rem">
      {@render titlebar()}
      <Button size="sm" kind="ghost" icon="close" label="Close" onclick={close} />
    </Line>
    {#if !drill && (surface === "group" || surface === "project" || surface === "board")}
      <Segment label="Group panel" mode="tabs" options={groupoptions} bind:value={grouptab} />
    {:else if !drill && surface === "agent" && agent}
      <Segment label="Session panel" mode="tabs" options={agentoptions} bind:value={agenttab} />
    {/if}
  </Stack>
{/snippet}

<Pane label="Inspector" skin="panel" {head}>
  {#if drill?.kind === "material"}
    <Materials {store} {detail} focus={drill.id} {inspect} />
  {:else if drill}
    <Detail {store} {detail} {data} {drill} {inspect} />
  {:else if surface === "agent" && agent}
    <Session {store} {detail} {data} {agent} tab={agenttab} {drill} {inspect} />
  {:else if grouptab === "tasks"}
    <Tasks {store} {detail} {inspect} />
  {:else if grouptab === "materials"}
    <Materials {store} {detail} {inspect} />
  {:else if grouptab === "workspace"}
    <Workspace {store} {detail} />
  {:else}
    <Tasks {store} {detail} {inspect} />
  {/if}
</Pane>
