<script lang="ts">
import { Empty, Icon, Card, Line, Stack, Text, Tag, Field, Button, Note, Modal, Rule } from "@workshop/components";
import type { Agent, Doctor, Finish, Inventory, Plan, Report, Workcheck, WorkshopClient } from "@workshop/client";
import type { Panel } from "../../lib/store";
import { digest, path as formatpath, groupretired, tone } from "../../lib/format";

let { detail, store }: Panel = $props();
let locked = $derived(groupretired(detail.group));
let workagents = $derived(detail.agents.filter((row) => !row.retired_at || Boolean(row.worktree_path)));
let repos = $derived([...new Set(workagents.map((row) => row.repo_root).filter((value): value is string => !!value))]);
let selected = $state("");
let doctor = $state<Doctor>();
let checks = $state<Record<string, { checkout?: Workcheck; result?: Finish }>>({});
let scan = $state<Inventory>();
let planned = $state<Plan>();
let applied = $state<{ report?: Report; retired?: boolean }>();
let root = $state("");
let targets = $state("");
let retained = $state("");
let reason = $state("");
let plan = $state("");
let pending = $state("");
let confirm = $state("");
let tools = $state(false);
let execute: () => void;

let appliednote = $derived(
  applied
    ? applied.retired
      ? "Cleanup plan retired."
      : "Cleanup applied · " + (applied.report?.complete ? "complete" : "partial")
    : "",
);

let repo = $derived(selected.trim() || repos[0] || "");
let basebranch = $derived(detail.agents.find((row) => row.repo_root === repo)?.base_branch ?? "main");

function ask(question: string, action: () => void) {
  confirm = question;
  execute = action;
}

function lines(value: string) {
  return value
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
}

function toggle(entry: string) {
  const list = lines(targets);
  targets = (list.includes(entry) ? list.filter((item) => item !== entry) : [...list, entry]).join("\n");
}

function inspect() {
  if (!repo) return;
  return store.run(
    "Doctor complete",
    async (api) => (await api.workspaceDoctor({ repo_root: repo })).doctor,
    (): Doctor => ({
      clean: true,
      dirty: false,
      detached: false,
      off_default: false,
      ahead: 0,
      behind: 0,
      diverged: false,
      stale: false,
      branch: basebranch,
      default_branch: basebranch,
      head_sha: "demo-head",
    }),
    (value) => (doctor = value),
  );
}

async function check(worktree: string, branch: string | null) {
  pending = worktree;
  await store.run(
    "Worktree checked",
    (api) => api.workspaceCheck({ worktree_root: worktree }),
    () => ({
      checkout: {
        dirty: false,
        reused: false,
        head_sha: "demo-head",
        ticket: { branch: branch ?? basebranch, root: worktree },
      } as Workcheck,
    }),
    (value) => (checks[worktree] = { ...checks[worktree], checkout: value.checkout }),
  );
  pending = "";
}

async function finish(agent: Agent, worktree: string, dry: boolean) {
  pending = worktree;
  if (!dry && agent.active_lease) await store.stop(agent);
  await store.run(
    dry ? "Dry run complete" : "Worktree finished",
    (api) => api.workspaceFinish({ worktree_root: worktree, dry_run: dry }),
    () => ({
      result: {
        outcome: dry ? "Ready" : "Removed",
        head_sha: "demo-head",
        reference: worktree,
        reason: null,
      } as Finish,
    }),
    (value) => (checks[worktree] = { ...checks[worktree], result: value.result }),
  );
  pending = "";
}

async function discover() {
  const target = root.trim() || repo;
  if (!target) return;
  pending = "scan";
  await store.run(
    "Inventory scanned",
    (api) => api.cleanupScan({ root: target }),
    () => ({ entries: { paths: ["dist", "target"], visited: 2, truncated: false } }),
    (value) => (scan = value.entries),
  );
  pending = "";
}

async function prepare() {
  const target = root.trim() || repo;
  if (!target) return;
  const body = { root: target, targets: lines(targets), retained: lines(retained), reason };
  pending = "plan";
  await store.run(
    "Review the plan before applying",
    async (api) => (await api.cleanupPlan(body)).plan,
    () => ({ version: 1, id: store.id(), created: Date.now(), reason, targets: [], retained: [] }) as unknown as Plan,
    (value) => {
      plan = value.id;
      planned = value;
    },
  );
  pending = "";
}

function run(
  label: string,
  live: (api: WorkshopClient) => Promise<{ report?: Report; retired?: boolean }>,
  demo: { report?: Report; retired?: boolean },
) {
  pending = "cleanup";
  return store
    .run(
      label,
      live,
      () => demo,
      (value) => (applied = value),
    )
    .finally(() => (pending = ""));
}

function mark(state?: { checkout?: Workcheck; result?: Finish }) {
  if (state?.result) return tone(state.result.outcome);
  if (state?.checkout) return state.checkout.dirty ? "warn" : "ok";
  return "neutral";
}

function commit(retire: boolean) {
  const body = { plan_id: plan };
  const prompt = (retire ? "Retire cleanup plan " : "Delete the targets in cleanup plan ") + plan + "?";
  const report = { id: plan, complete: true, preserved: true, rows: [] } as unknown as Report;
  ask(prompt, () => {
    if (retire) run("Plan retired", (api) => api.cleanupRetire(body), { retired: true });
    else run("Cleanup applied", (api) => api.cleanupApply(body), { report });
  });
}

function close(value: boolean) {
  if (!value) confirm = "";
}

function proceed() {
  confirm = "";
  execute();
}
</script>

{#snippet doctoraction()}
  <Line gap="0.3rem">
    <Button size="sm" kind="ghost" icon="branch" label="Doctor" disabled={!repo} onclick={inspect} />
    <Button size="sm" kind="ghost" icon="sliders" label="Tools" onclick={() => (tools = true)} />
  </Line>
{/snippet}

{#snippet modaldoctor()}
  <Button size="sm" kind="ghost" icon="branch" label="Doctor" disabled={!repo} onclick={inspect} />
{/snippet}

{#snippet health(info: Doctor)}
  <Line flow="fold" gap="0.4rem">
    <Tag tone={info.clean ? "ok" : "warn"} dot>{info.clean ? "Clean" : "Attention"}</Tag>
    <Tag><Text kind="mono">{info.branch ?? "Detached"}</Text></Tag>
    <Tag><Text kind="mono">{digest(info.head_sha)}</Text></Tag>
  </Line>
  <Text kind="muted">{info.ahead} ahead · {info.behind} behind</Text>
{/snippet}

{#snippet repoinfo(compact: boolean)}
  <Line flow="fold" justify="space-between" gap="0.4rem">
    <Line flow="fold" gap="0.35rem">
      <Icon name="folder" size={14} />
      <Text kind="mono">{compact ? formatpath(repo) : repo}</Text>
    </Line>
    <Tag><Icon name="branch" size={12} /><Text kind="mono">{basebranch}</Text></Tag>
  </Line>
  {#if doctor}
    {@render health(doctor)}
  {:else}
    <Text kind="muted">Run Doctor to inspect primary checkout cleanliness and HEAD.</Text>
  {/if}
{/snippet}

{#snippet summary(agent: Agent, worktree: string, state: { checkout?: Workcheck; result?: Finish } | undefined)}
  <Text kind="mono">{formatpath(worktree)}</Text>
  <Line flow="fold" justify="space-between" gap="0.35rem">
    <Line flow="fold" gap="0.35rem">
      <Button size="sm" label="Check" disabled={!!pending} onclick={() => check(worktree, agent.branch)} />
      <Button size="sm" kind="ghost" label="Manage" onclick={() => (tools = true)} />
    </Line>
    {#if state?.result}
      <Tag tone={tone(state.result.outcome)}>{state.result.outcome}</Tag>
    {:else if state?.checkout}
      <Tag tone={state.checkout.dirty ? "warn" : "ok"} dot>{state.checkout.dirty ? "Dirty" : "Clean"}</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet checkout(agent: Agent, worktree: string, state: { checkout?: Workcheck; result?: Finish } | undefined)}
  <Text kind="mono">{worktree}</Text>
  <Line flow="fold" gap="0.35rem">
    <Button size="sm" label="Check" disabled={!!pending} onclick={() => check(worktree, agent.branch)} />
    <Button size="sm" label="Dry Run" disabled={!!pending} onclick={() => finish(agent, worktree, true)} />
    {#if !locked}
      <Button
        size="sm"
        label={agent.active_lease ? "Stop & Finish" : "Finish"}
        kind="danger"
        disabled={!!pending}
        onclick={() => ask("Finish and remove worktree " + worktree + "?", () => finish(agent, worktree, false))}
      />
    {/if}
  </Line>
  {#if state?.checkout}
    <Line flow="fold" gap="0.4rem">
      <Tag tone={state.checkout.dirty ? "warn" : "ok"} dot>{state.checkout.dirty ? "Dirty" : "Clean"}</Tag>
      <Text kind="mono">{digest(state.checkout.head_sha)}</Text>
    </Line>
  {/if}
  {#if state?.result}
    <Note tone={tone(state.result.outcome)}>
      <Tag tone={tone(state.result.outcome)}>{state.result.outcome}</Tag>
      <Text kind="mono">{state.result.reference}</Text>
    </Note>
  {/if}
{/snippet}

{#snippet worktree(agent: Agent, compact: boolean)}
  {@const dir = agent.worktree_path}
  {@const fallback = agent.cwd ?? agent.repo_root}
  {@const state = dir ? checks[dir] : undefined}
  <Card compact mark={mark(state)}>
    <Line flow="fold" justify="space-between" gap="0.4rem">
      <Text kind="heading" as="span">{agent.name}</Text>
      {#if agent.branch}
        <Tag><Icon name="branch" size={12} /><Text kind="mono">{agent.branch}</Text></Tag>
      {:else if fallback}
        <Tag><Icon name="folder" size={12} /><Text kind="mono">{formatpath(fallback)}</Text></Tag>
      {:else}
        <Tag>Group dir</Tag>
      {/if}
    </Line>
    {#if dir && compact}
      {@render summary(agent, dir, state)}
    {:else if dir}
      {@render checkout(agent, dir, state)}
    {:else}
      <Text kind="muted">No separate worktree</Text>
    {/if}
  </Card>
{/snippet}

{#snippet scanpaths(paths: string[])}
  <Line flow="fold" gap="0.35rem">
    {#each paths as entry}
      <Button
        size="sm"
        kind={lines(targets).includes(entry) ? "primary" : "secondary"}
        label={entry}
        onclick={() => toggle(entry)}
      />
    {:else}
      <Text kind="muted">No ignored directories found</Text>
    {/each}
  </Line>
{/snippet}

{#snippet cleanup()}
  <Stack gap="0.65rem">
    <Field label="Checkout root" placeholder={repo || "/path/to/checkout"} bind:value={root} mono />
    <Line justify="space-between">
      <Text kind="muted">{scan ? scan.visited + " entries visited" : "Scan ignored directories"}</Text>
      <Button size="sm" label="Scan" disabled={!!pending || !(root.trim() || repo)} onclick={discover} />
    </Line>
    {#if scan}
      {@render scanpaths(scan.paths)}
    {/if}
    <Field label="Targets (one per line)" multiline rows={2} mono bind:value={targets} />
    <Field label="Retain (one per line)" multiline rows={2} mono bind:value={retained} />
    <Field label="Reason" placeholder="Reclaim build caches" bind:value={reason} />
    <Button
      size="sm"
      kind="primary"
      label="Plan Cleanup"
      onclick={prepare}
      disabled={!!pending || !(root.trim() || repo) || !reason.trim() || !lines(targets).length}
    />
    {#if planned}
      <Note tone="accent">Planned · <Text kind="mono">{planned.id}</Text></Note>
    {/if}
    <Field label="Plan ID" mono bind:value={plan} />
    <Line gap="0.4rem">
      <Button
        size="sm"
        label="Apply"
        kind="danger"
        disabled={!!pending || !plan.trim()}
        onclick={() => commit(false)}
      />
      <Button size="sm" label="Retire" disabled={!!pending || !plan.trim()} onclick={() => commit(true)} />
    </Line>
    {#if appliednote}
      <Note tone="ok">{appliednote}</Note>
    {/if}
  </Stack>
{/snippet}

{#snippet repopicker()}
  <Line flow="fold" gap="0.3rem">
    {#each repos as entry}
      <Button
        size="sm"
        kind={repo === entry ? "primary" : "secondary"}
        label={formatpath(entry)}
        onclick={() => (selected = entry)}
      />
    {/each}
  </Line>
{/snippet}

<Stack gap="0.8rem">
  <Rule label="Repository" action={doctoraction} />
  <Card compact mark={doctor ? (doctor.clean ? "ok" : "warn") : "neutral"}>
    {#if repos.length > 1}
      {@render repopicker()}
    {/if}
    {#if repo}
      {@render repoinfo(true)}
    {:else}
      <Text kind="muted">No repository mounted yet.</Text>
    {/if}
  </Card>

  <Rule label="Agent Worktrees" />
  {#each workagents as agent (agent.id)}
    {@render worktree(agent, true)}
  {:else}
    <Empty icon="branch" title="No agents yet" hint="Agent directories and worktrees will appear here." />
  {/each}

  <Button size="sm" kind="secondary" icon="sliders" label="Open Workspace Tools" onclick={() => (tools = true)} />
</Stack>

<Modal title="Workspace Tools" size="lg" bind:open={tools}>
  <Stack gap="0.9rem">
    <Rule label="Repository & Doctor" action={modaldoctor} />
    <Card compact mark={doctor ? (doctor.clean ? "ok" : "warn") : "neutral"}>
      {#if repos.length > 1}
        {@render repopicker()}
      {/if}
      {#if repo}
        {@render repoinfo(false)}
      {:else}
        <Field label="Repository path (optional)" placeholder="/path/to/repo" bind:value={selected} mono />
        <Text kind="muted">No repository mounted yet.</Text>
      {/if}
    </Card>

    <Rule label="Agent Worktrees" />
    {#each workagents as agent (agent.id)}
      {@render worktree(agent, false)}
    {:else}
      <Empty icon="branch" title="No agents yet" hint="Agent directories and worktrees will appear here." />
    {/each}

    {#if !locked}
      <Rule label="Controlled Cleanup" />
      {@render cleanup()}
    {/if}
  </Stack>
</Modal>

<Modal title="Confirm workspace change" bind:open={() => !!confirm, close}>
  <Text block>{confirm}</Text>
  <Line justify="end">
    <Button label="Cancel" kind="ghost" onclick={() => (confirm = "")} />
    <Button label="Confirm" kind="danger" onclick={proceed} />
  </Line>
</Modal>
