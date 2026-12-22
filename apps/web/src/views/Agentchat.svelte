<script lang="ts" module>
export function mark(map: Record<string, boolean>, id: string, busy: boolean): Record<string, boolean> {
  if (busy) return { ...map, [id]: true };
  const next = { ...map };
  delete next[id];
  return next;
}

export async function guard<T>(
  id: string,
  read: () => Record<string, boolean>,
  write: (next: Record<string, boolean>) => void,
  task: () => Promise<T>,
  fallback: T,
): Promise<T> {
  if (read()[id]) return fallback;
  write(mark(read(), id, true));
  try {
    return await task();
  } finally {
    write(mark(read(), id, false));
  }
}
</script>

<script lang="ts">
import {
  Thread,
  Bubble,
  Composer,
  Line,
  Button,
  Tag,
  Text,
  Note,
  Empty,
  Prose,
  telemetryscope,
} from "@workshop/components";
import type { Agent, Snapshot, Turn, Turnorigin, Turnsteer } from "@workshop/client";
import { unwrap, type Envelopematerial } from "../chat/envelope";
import { queued, segments, splitprompt } from "../chat/steer";
import type { Drill, Panel } from "../lib/store";
import { emptydrafts, type Drafts } from "../lib/drafts";
import {
  active,
  clock,
  ctxlabel,
  datetime,
  groupretired,
  harnessicon,
  isleader,
  pulse,
  tokens,
  tone,
} from "../lib/format";
import Rebind from "../lib/components/Rebind.svelte";
import Retirebanner from "./group/Retirebanner.svelte";

let {
  store,
  detail,
  data,
  drafts = emptydrafts(),
  agent,
  drill,
  inspector,
  toggle,
  inspect,
  back,
}: Panel & {
  data: Snapshot;
  drafts?: Drafts;
  agent: Agent;
  drill: Drill | null;
  inspector: boolean;
  toggle: () => void;
  inspect: (target: Drill) => void;
  back: () => void;
} = $props();

let rebinding = $state(false);
let sending = $state<Record<string, boolean>>({});
let cancelling = $state<Record<string, boolean>>({});
let locked = $derived(groupretired(detail.group));

telemetryscope(() => ({ surface: "agent", group_id: detail.group.id }));

let template = $derived(agent.template_id ? data.templates.find((row) => row.id === agent.template_id) : undefined);
let running = $derived(!agent.retired_at && !!agent.active_lease && active(agent.turn_state));
let phase = $derived(agent.retired_at ? "retired" : agent.active_lease ? agent.turn_state : "stopped");
let turns = $derived(detail.turns.filter((row) => row.agent_id === agent.id));
let win = $derived(data.turnwindows[agent.id]);
let modelpill = $derived((template ? template.name + " · " : "") + agent.model);
let context = $derived.by(() => {
  const live = ctxlabel(data.usage[agent.id]);
  if (live) return live;
  for (let i = turns.length - 1; i >= 0; i -= 1) {
    const label = ctxlabel(turns[i].usage);
    if (label) return label;
  }
  return "";
});

$effect(() => {
  const target = agent.group_id;
  const member = agent.id;
  store.select(target, member);
  if (store.api) void store.loadturns(target, member);
});

function interrupt(target: Agent) {
  return store.run(
    "Turn interrupted",
    async (api) => {
      await api.cancelAgent(target.group_id, target.id);
      return { ...target, turn_state: "cancelled" } as Agent;
    },
    (): Agent => ({ ...target, turn_state: "cancelled" }),
    (value) => store.change({ type: "agent_changed", data: value }),
  );
}

function cancel() {
  if (!agent) return Promise.resolve(false);
  const target = agent;
  return guard(
    target.id,
    () => cancelling,
    (next) => (cancelling = next),
    () => interrupt(target),
    false,
  );
}

async function send() {
  if (!agent || !agent.active_lease) return;
  const target = agent;
  const id = target.id;
  const text = drafts.agent[id];
  if (!text?.trim()) return;
  const steer = running;
  await guard(
    id,
    () => sending,
    (next) => (sending = next),
    async () => {
      if ((await store.prompt(target, text, steer)) && drafts.agent[id] === text) drafts.agent[id] = "";
    },
    undefined,
  );
}

function turnmeta(turn: Turn) {
  const parts = [turn.model];
  if (turn.usage.total > 0) parts.push(tokens(turn.usage.total) + " tok");
  parts.push(clock(turn.started_at));
  return parts.join(" · ");
}

function toolsummary(turn: Turn) {
  const names = [...new Set(turn.tools.map((item) => item.tool))].slice(0, 3).join(", ");
  const count = turn.tools.length;
  return count + (count === 1 ? " tool · " : " tools · ") + names;
}

function latesttool(turn: Turn) {
  const last = turn.tools.at(-1);
  if (!last) return "Thinking…";
  const text = last.detail.trim();
  const detail = text.length > 72 ? text.slice(0, 72) + "…" : text;
  return detail ? last.tool + " · " + detail : last.tool;
}

function turnorigin(turn: Turn): Turnorigin {
  if (turn.origin) return turn.origin;
  const text = turn.prompt.trimStart();
  if (text.startsWith("[Board #") || text.startsWith("[Board Inbox") || text.startsWith("<workshop-board"))
    return "board";
  if (text.startsWith("<workshop-task")) return "task";
  if (text.startsWith("<workshop-system")) return "system";
  return "human";
}

function promptrole(origin: Turnorigin, kind?: string): "user" | "relay" | "system" {
  if (kind === "system" || origin === "system") return "system";
  if (kind === "board" || kind === "task" || kind === "channel" || origin === "board" || origin === "task")
    return "relay";
  return "user";
}

function unpack(raw: string, origin: Turnorigin, source?: string | null) {
  return unwrap(raw, {
    origin,
    source,
    groups: data.groups,
    agents: detail.agents,
    posts: detail.posts,
    secretaryid: data.secretary?.group_id,
    group: detail.group,
  });
}

function agenticon(item: Agent) {
  if (data.secretary?.group_id === detail.group.id) return "secretary" as const;
  return isleader(item) ? ("leader" as const) : ("worker" as const);
}

function matlabel(item: Envelopematerial) {
  const file = detail.materials.find((row) => row.id === item.id);
  return file ? file.name + " v" + file.version : item.label;
}

function retirednote(item: Agent) {
  const when = item.retired_at ? datetime(item.retired_at) : "";
  const parts = ["Session retired"];
  if (when) parts.push(when);
  if (item.retire_reason) parts.push(item.retire_reason);
  return parts.join(" · ");
}
</script>

{#snippet head()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Line flow="fold" gap="0.4rem">
      <Button size="sm" kind="ghost" label={detail.group.title} onclick={back} />
      <Text kind="muted">/</Text>
      <Text kind="heading" as="h2">{agent.name}</Text>
      <Tag tone={tone(phase)} dot={!!agent.active_lease} pulse={pulse(phase)}>{phase.replace("_", " ")}</Tag>
      {#if locked}
        <Tag tone="warn">Group Retired</Tag>
      {/if}
      {#if context}
        <Tag><Text kind="mono">{context}</Text></Tag>
      {/if}
    </Line>
    <Line gap="0.25rem">
      <Button
        size="sm"
        kind={inspector ? "secondary" : "ghost"}
        icon="panel"
        label={inspector ? "Hide" : "Inspect"}
        onclick={toggle}
      />
    </Line>
  </Line>
{/snippet}

{#snippet livestatus(turn: Turn)}
  <Note tone="accent">
    <Line flow="fold" gap="0.45rem">
      <Tag tone="accent" dot pulse>Live</Tag>
      <Text kind="mono">{latesttool(turn)}</Text>
    </Line>
  </Note>
{/snippet}

{#snippet turnextra(turn: Turn)}
  <Button
    size="sm"
    kind="ghost"
    icon="terminal"
    label={toolsummary(turn)}
    onclick={() => inspect({ kind: "turn", id: turn.id })}
  />
{/snippet}

{#snippet matbuttons(items: Envelopematerial[])}
  {#each items as item (item.id)}
    <Button
      size="sm"
      kind="ghost"
      icon="clip"
      label={matlabel(item)}
      track="envelope-material"
      onclick={() => inspect({ kind: "material", id: item.id })}
    />
  {/each}
{/snippet}

{#snippet promptbubble(turn: Turn, prompt: string, selected: boolean)}
  {@const origin = turnorigin(turn)}
  {@const parsed = unpack(prompt, origin, turn.source_label)}
  <Bubble
    role={promptrole(origin, parsed.kind)}
    author={parsed.author}
    icon={parsed.icon}
    badge={parsed.badge}
    tone={parsed.tone}
    chips={parsed.chips}
    meta={clock(turn.started_at)}
    active={selected}
    onclick={() => inspect({ kind: "turn", id: turn.id })}
  >
    <Prose text={parsed.body} />
    {#snippet extra()}
      {#if parsed.materials.length}
        {@render matbuttons(parsed.materials)}
      {/if}
    {/snippet}
  </Bubble>
{/snippet}

{#snippet turnpair(turn: Turn)}
  {@const selected = drill?.kind === "turn" && drill.id === turn.id}
  {@const live = !agent.retired_at && active(turn.state) && turn.lease_id === agent.active_lease}
  {@const split = splitprompt(turn)}
  {#if split.prompt}
    {@render promptbubble(turn, split.prompt, selected)}
  {/if}
  {#each segments(turn, live) as row (row.key)}
    {#if row.kind === "steer"}
      {@render steerbubble(turn, row.steer, row.pending)}
    {:else}
      {@render agentbubble(turn, row.text, row.tail, selected, live)}
    {/if}
  {/each}
{/snippet}

{#snippet agentbubble(turn: Turn, text: string, tail: boolean, selected: boolean, live: boolean)}
  <Bubble
    role="agent"
    author={agent.name}
    icon={agenticon(agent)}
    meta={tail ? turnmeta(turn) : clock(turn.started_at)}
    active={selected}
    live={tail && live}
    onclick={() => inspect({ kind: "turn", id: turn.id })}
  >
    {#if text.trim()}
      <Prose text={tail ? text : text.trim()} />
    {:else if tail && live}
      {@render livestatus(turn)}
    {:else if tail && !turn.error}
      <Text kind="muted">No text output</Text>
    {/if}
    {#if tail && turn.error}
      <Note tone="danger">{turn.error}</Note>
    {/if}
    {#snippet extra()}
      {#if tail && turn.tools.length}
        {@render turnextra(turn)}
      {/if}
    {/snippet}
  </Bubble>
{/snippet}

{#snippet steerbubble(turn: Turn, steer: Turnsteer, pending: boolean)}
  {@const parsed = unpack(steer.text, steer.origin, steer.source_label)}
  <Bubble
    role={promptrole(steer.origin, parsed.kind)}
    author={parsed.author}
    icon={parsed.icon}
    badge="STEER"
    tone="accent"
    chips={parsed.chips}
    meta={clock(steer.sent_at)}
    onclick={() => inspect({ kind: "turn", id: turn.id })}
  >
    <Prose text={parsed.body} />
    {#snippet extra()}
      {#if pending}
        <Tag tone="accent" dot pulse>{queued(steer) ? "Queued" : "Steering"}</Tag>
      {/if}
      {#if parsed.materials.length}
        {@render matbuttons(parsed.materials)}
      {/if}
    {/snippet}
  </Bubble>
{/snippet}

{#snippet leftbar()}
  <Button
    size="sm"
    kind="ghost"
    icon={harnessicon(agent.harness)}
    label={modelpill}
    onclick={() => (rebinding = true)}
  />
{/snippet}

{#snippet rightbar()}
  {#if running}
    <Button
      size="sm"
      kind="secondary"
      icon="stop"
      label="Interrupt"
      disabled={Boolean(cancelling[agent.id])}
      onclick={cancel}
    />
  {/if}
  <Button
    size="sm"
    kind="primary"
    icon={running ? "steer" : "send"}
    label={running ? "Steer" : "Send"}
    disabled={Boolean(sending[agent.id]) || !drafts.agent[agent.id]?.trim()}
    onclick={send}
  />
{/snippet}

{#snippet foot()}
  {#if agent.retired_at}
    <Note>
      <Text>{retirednote(agent)}</Text>
    </Note>
  {:else if locked}
    <Retirebanner group={detail.group} />
  {:else if agent.active_lease}
    <Composer
      label={running ? "Steer this turn" : "Message " + agent.name}
      track={running ? "agent-steer" : "agent-send"}
      placeholder={running ? "Steer or clarify the live turn…" : "Message " + agent.name + "…"}
      bind:value={() => drafts.agent[agent.id] ?? "", (value) => (drafts.agent[agent.id] = value)}
      left={leftbar}
      right={rightbar}
      onsubmit={send}
    />
  {:else}
    <Note>
      <Line justify="space-between" flow="fold">
        <Text>Session is stopped. Start a new session to resume.</Text>
        <Button size="sm" label="Start" icon="refresh" kind="primary" onclick={() => (rebinding = true)} />
      </Line>
    </Note>
  {/if}
{/snippet}

<Thread
  label="Agent conversation"
  key={agent.id}
  {head}
  {foot}
  hasolder={win?.hasolder ?? false}
  hasnewer={win?.hasnewer ?? false}
  loadingolder={Boolean(win?.loaded && win?.loadingolder)}
  loadingnewer={win?.loadingnewer ?? false}
  onolder={() => store.loadolderturns(agent.group_id, agent.id)}
  onnewer={() => store.loadnewerturns(agent.group_id, agent.id)}
>
  {#each turns as turn (turn.id)}
    {@render turnpair(turn)}
  {:else}
    {#if !win?.loadingolder}
      <Empty
        icon={harnessicon(agent.harness)}
        title={"Message " + agent.name}
        hint={modelpill + " · " + agent.effort + " effort"}
      />
    {/if}
  {/each}
</Thread>

{#if !agent.retired_at && !locked}
  <Rebind {store} {agent} templates={data.templates} bind:open={rebinding} />
{/if}
