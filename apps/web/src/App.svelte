<script lang="ts" module>
import type { Localtarget } from "@workshop/components";

export async function openpath(target: Localtarget, warn: (text: string, error?: boolean) => void) {
  const init = { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(target) };
  const res = await fetch("/api/local/open", init).catch((err) => new Error(err?.message ?? String(err)));
  if (!(res instanceof Error) && res.ok) return;
  const raw = res instanceof Error ? null : await res.json().catch(() => null);
  const msg = raw?.error?.message ?? raw?.message ?? raw?.error ?? (res instanceof Error ? res.message : "");
  warn(typeof msg === "string" && msg ? msg : `Cannot open ${target.path}`, true);
}
</script>

<script lang="ts">
import Header from "./lib/components/Header.svelte";
import Rail from "./lib/components/Rail.svelte";
import Create from "./lib/components/Create.svelte";
import Materialmodal from "./lib/components/Materialmodal.svelte";
import Upgrade from "./lib/components/Upgrade.svelte";
import Hintmodal from "./lib/components/Hintmodal.svelte";
import Dashboardview from "./views/Dashboard.svelte";
import Harnesses from "./views/Harnesses.svelte";
import Templates from "./views/Templates.svelte";
import Groupdash from "./views/Groupdash.svelte";
import Dockbar from "./dock/Dockbar.svelte";
import Groupchat from "./views/Groupchat.svelte";
import Projectview from "./views/Project.svelte";
import Agentchat from "./views/Agentchat.svelte";
import Channels from "./channels/Channels.svelte";
import { WorkshopClient, empty } from "@workshop/client";
import type { Dashboard, Dashboardwindow, Dashtab, Harnessinfo, Theme } from "@workshop/client";
import { Shell, Frame, Line, Empty, Button, Note, Toast, Band, Splash } from "@workshop/components";
import { setopener, settelemetry, telemetryscope, type Sign, type Tone } from "@workshop/components";
import { daemonnote, safereload, singleflight, syncconnect } from "./lib/daemon";
import { formathash, jumptelemetry, navnext, parsehash, type Desk } from "./lib/route";
import { load, Store, view, type Drill, type Upgrademode } from "./lib/store";
import { loaddrafts, savedrafts, type Drafts } from "./lib/drafts";
import { getrecorder } from "./recorder";
import { groupretired, isleader, tagsign, usertags } from "./lib/format";
import { demodashboard, demoharnesses } from "./lib/fixture";
import { remember } from "./window/swr";
import { applytheme, detectlight, parsedashtab, parsetheme } from "./window/theme";
import { readdashtab, readtheme, resolvetone, watchlight } from "./window/theme";

type Groupdetail = ReturnType<typeof view>;

let { ready = false }: { ready?: boolean } = $props();

const initial = parsehash(globalThis.location?.hash ?? "");
const desks = new Set(["group", "project", "board", "agent"]);
const top = new Set(["dashboard", "channels", "harnesses", "templates"]);

let theme = $state<Theme>(readtheme());
let preferslight = $state(detectlight());
let tone = $derived<Tone>(resolvetone(theme, preferslight));
let surface = $state(initial.surface);
let dashtab = $state<Dashtab | undefined>(initial.tab);
let selected = $state(initial.group);
let focus = $state(initial.agent);
let scope = $state("");
let span = $state<Dashboardwindow>("24h");
let channelspan = $state<Dashboardwindow>("24h");
let modal = $state("");
let parentid = $state("");
let hintopen = $state(false);
let materialid = $state(initial.material ?? "");
let matint = $state("");
let focuskey = $state(0);
let lastdesk = $state<Desk>(desks.has(initial.surface) ? (initial.surface as Desk) : "group");
let status = $state("Connecting");
let warning = $state("");
let booting = $state(true);
let busy = $state(false);
let upgrading = $state(false);
let stale = $state(false);
let loadedweb = $state<string | null>(null);
let probing = $state(false);
let metricsbusy = $state(false);
let serial = 0;
let notes = $state<{ id: string; text: string; tone: "warn" | "ok" }[]>([]);
let drafts = $state<Drafts>(loaddrafts());
let data = $state.raw(empty());
let store = $state.raw(new Store(empty()));
let liveharnesses = $state.raw<Harnessinfo[]>([]);
let livedashboard = $state.raw<Dashboard>(demodashboard(empty()));

let group = $derived(data.groups.find((row) => row.id === selected) ?? data.groups[0]);
telemetryscope(() => ({ surface, group_id: group?.id ?? null }));
let detail = $derived(group && view(data, group));
let activeagent = $derived(
  detail?.agents.find((row) => row.id === focus) ?? detail?.agents.find((row) => !row.retired_at),
);
let focused = $derived(activeagent?.id ?? "");
let harnesses = $derived(store.api ? liveharnesses : demoharnesses(data));
let dashboard = $derived(store.api ? livedashboard : demodashboard(data, scope || undefined));
let activedashtab = $derived<Dashtab>(dashtab ?? parsedashtab(data.preferences?.dashboard_tab) ?? readdashtab());
let webstale = $derived(
  stale || Boolean(loadedweb && data.daemon?.web_version && data.daemon.web_version !== loadedweb),
);

let feedbacktargets = $derived.by(() => {
  const secid = data.secretary?.group_id;
  if (!secid) return [];
  const rank = (a: { name: string; tags: string[] }) => {
    const t = a.tags.map((item) => item.toLowerCase());
    const n = a.name.toLowerCase();
    if (t.includes("domain:platform") || n === "forge" || n === "platform-sec") return 0;
    if (t.includes("secretary:feedback-triage") || n === "feedback-triage") return 1;
    return isleader(a) ? 2 : 3;
  };
  const seats = data.agents
    .filter((row) => row.group_id === secid && !row.retired_at)
    .sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  return seats.map((agent, idx) => {
    const tags = usertags(agent.tags);
    const domain = tags.find((tag) => tag.toLowerCase().startsWith("domain:"));
    const known = (domain && tagsign(domain) ? domain : null) ?? tags.find((tag) => tagsign(tag));
    const icon: Sign = (known ? tagsign(known) : null) ?? (isleader(agent) ? "leader" : "secretary");
    return {
      id: agent.id,
      label: "@" + agent.name,
      icon,
      badge: domain ? domain.slice(7) : isleader(agent) ? "leader" : undefined,
      default: idx === 0,
    };
  });
});

let disposed = false;

function notify(text: string, error = false) {
  notes = [...notes.slice(-2), { id: String(++serial), text, tone: error ? "warn" : "ok" }];
}

async function reprobe() {
  if (probing) return;
  probing = true;
  try {
    liveharnesses = await store.probe();
    store.update((cur) => ({ ...cur, harnesses: liveharnesses }));
  } catch (error) {
    notify(error instanceof Error ? error.message : String(error), true);
  }
  probing = false;
}

async function refreshdash(groupid?: string, range?: Dashboardwindow) {
  if (metricsbusy) return;
  metricsbusy = true;
  try {
    livedashboard = await store.metrics(groupid, range);
  } catch (error) {
    notify(error instanceof Error ? error.message : String(error), true);
  }
  metricsbusy = false;
}

const api = () => new WorkshopClient("", undefined, 8000);
async function loadall() {
  if (disposed) return;
  busy = true;
  const client = api();
  let loaded;
  try {
    loaded = await load(client, store.api ? store.data : undefined, selected || undefined);
    warning = "";
  } catch {
    warning = "Cannot reach the workshop daemon.";
    if (store.api || status === "Demo") return;
  } finally {
    busy = false;
  }
  if (disposed) return;
  store.close();
  modal = "";
  const next = new Store(loaded?.data, loaded ? client : undefined, (v) => store === next && (data = v), notify);
  store = next;
  data = next.data;
  if (loaded) {
    if (loadedweb === null && loaded.data.daemon?.web_version) loadedweb = loaded.data.daemon.web_version;
    getrecorder()?.context({
      base: client.base,
      boot: loaded.data.daemon?.boot_id,
      web: loaded.data.daemon?.web_version ?? undefined,
    });
    liveharnesses = loaded.harnesses;
    livedashboard = loaded.dashboard;
    if (loaded.focus) remember(loaded.focus.id, "all", loaded.focus.dashboard);
  }
  if (loaded && (span !== "all" || scope)) void refreshdash(scope || undefined, span);
  status = loaded ? "Connecting" : "Demo";
  next.listen((online) => {
    const prev = status;
    status = online ? "Live" : "Reconnecting";
    if (online && prev === "Reconnecting" && store === next) void sync(next);
  });
  booting = false;
}
const refresh = singleflight(loadall);
const runonce = syncconnect();
const sync = (target: Store) => {
  if (!target.api || disposed || store !== target) return;
  const apply = (latest: typeof target.data.daemon) =>
    latest && store === target && target.change({ type: "daemon_changed", data: latest });
  void runonce(target.api, target.data.daemon, refresh, notify, apply, () => (stale = true));
};

async function runupgrade(task: () => Promise<unknown>) {
  if (upgrading) return;
  upgrading = true;
  await task();
  upgrading = false;
}

async function checkdaemon() {
  if (!store.api) return;
  try {
    const latest = await store.check();
    if (latest) notify(daemonnote(latest));
  } catch (error) {
    notify(error instanceof Error ? error.message : String(error), true);
  }
}

function navigate(next: string) {
  const moved = navnext({ surface, lastdesk, scope, tab: dashtab }, next);
  surface = moved.surface;
  scope = moved.scope;
  if (moved.refresh) void refreshdash(undefined, span);
}

function opentelemetry(groupid: string) {
  const moved = jumptelemetry({ surface, lastdesk, scope, tab: dashtab }, groupid);
  surface = moved.surface;
  scope = moved.scope;
  dashtab = moved.tab;
  void refreshdash(groupid, span);
}

function selectdesk(next: Desk, groupid = selected, agentid = focus) {
  selected = groupid;
  focus = agentid;
  surface = next;
  lastdesk = next;
  materialid = "";
  matint = "";
}

const choose = (id: string) => selectdesk(surface === "project" || surface === "board" ? surface : "group", id);
const switchmode = (next: "group" | "project" | "board") => selectdesk(next);
const openagent = (groupid: string, agentid: string) => selectdesk("agent", groupid, agentid);
const continueagent = (groupid: string, agentid: string) => ((focuskey += 1), selectdesk("agent", groupid, agentid));
const openmaterial = (id: string, interaction: string) => ((materialid = id), (matint = interaction));
const addagent = () => (modal = "agent");
const dismiss = (id: string) => (notes = notes.filter((note) => note.id !== id));
const selectdashtab = (next: Dashtab) => (dashtab = next);
const trigger = (mode: Upgrademode = false) => runupgrade(() => store.upgrade(mode));
const cancelupgrade = () => runupgrade(() => store.cancelupgrade());
const reloadpage = () => void safereload(data.daemon?.web_version ?? undefined);
const pick = (id: string) => selectdesk("group", id);
const newgroup = (parent = "") => ((parentid = parent), (modal = "group"));
const drillinto = (target: Drill) => {
  if (target.kind === "material") (materialid = target.id), (matint = "");
  else if (target.kind === "post") switchmode("board");
};
const ontheme = (next: Theme) => {
  theme = next;
  applytheme(next, preferslight);
  void store.updatePreferences({ theme: next });
};

$effect(() => {
  if (data.preferences?.theme) theme = parsetheme(data.preferences.theme);
  applytheme(theme, preferslight);
});
$effect(() => {
  const client = store.api;
  settelemetry((events) => void client?.postTelemetry(events).catch(() => {}));
  setopener((target) => openpath(target, notify));
  return () => (settelemetry(null), setopener(null));
});
$effect(() => savedrafts(drafts));

$effect(() => {
  if (!globalThis.history?.replaceState || !globalThis.location) return;
  if (!data.groups.length && !top.has(surface)) return;
  const next = formathash({
    surface,
    group: group?.id ?? selected,
    agent: activeagent?.id ?? focus,
    tab: surface === "dashboard" ? activedashtab : undefined,
    material: materialid || undefined,
  });
  if (next && globalThis.location.hash !== next) globalThis.history.replaceState(null, "", next);
  getrecorder()?.context({
    route: next || globalThis.location.hash || "#/",
    boot: data.daemon?.boot_id,
    web: data.daemon?.web_version ?? undefined,
  });
});

$effect(() => {
  disposed = false;
  const onhash = () => {
    const route = parsehash(globalThis.location?.hash ?? "");
    surface = route.surface;
    if (route.surface === "dashboard" && route.tab) dashtab = route.tab;
    if (route.group) selected = route.group;
    if (route.agent) focus = route.agent;
    materialid = route.material ?? "";
    matint = "";
  };
  globalThis.addEventListener?.("hashchange", onhash);
  const stoptheme = watchlight((light) => (preferslight = light));
  void Promise.resolve().then(refresh);
  return () => {
    disposed = true;
    stoptheme();
    globalThis.removeEventListener?.("hashchange", onhash);
    store.close();
  };
});
</script>

{#snippet alert()}
  <Band skin="panel" compact>
    <Note tone="warn">
      <Line flow="fold" justify="space-between">
        {store.api ? "Refresh failed." : "Offline demo · Changes stay in memory."} {warning}
        <Button label="Retry" size="sm" {busy} onclick={refresh} />
      </Line>
    </Note>
  </Band>
{/snippet}

{#snippet groupchat(current: Groupdetail)}
  {#if surface === "project"}
    <Projectview {store} detail={current} add={addagent} mode={switchmode} />
  {:else if surface === "board"}
    <Groupchat {store} detail={current} {drafts} inspect={drillinto} add={addagent} mode={switchmode} />
  {:else}
    <Groupdash
      {store}
      detail={current}
      {data}
      inspect={drillinto}
      openagent={(agentid) => openagent(current.group.id, agentid)}
      {opentelemetry}
      add={addagent}
      {newgroup}
      navigate={choose}
      mode={switchmode}
    />
  {/if}
{/snippet}

{#snippet emptyagent(retired: boolean)}
  <Frame>
    <Empty icon="seat" title="No runtime agents yet" hint="Spawn an agent to start a direct session.">
      {#if !retired}
        <Button label="Spawn Agent" icon="plus" kind="primary" onclick={addagent} />
      {/if}
    </Empty>
  </Frame>
{/snippet}

{#snippet desk()}
  {#if detail && surface === "agent" && activeagent}
    <Agentchat
      {store}
      {detail}
      {data}
      {drafts}
      agent={activeagent}
      {focuskey}
      inspect={drillinto}
      back={() => choose(detail.group.id)}
    />
  {:else if detail && surface === "agent"}
    {@render emptyagent(groupretired(detail.group))}
  {:else if detail}
    {#key detail.group.id}
      {@render groupchat(detail)}
    {/key}
  {/if}
{/snippet}

{#snippet body()}
  {#if booting && !ready}
    <Splash label="Loading workspace…" />
  {:else if surface === "dashboard"}
    <Dashboardview
      {store}
      {data}
      {dashboard}
      bind:scope
      bind:window={span}
      tab={activedashtab}
      ontab={selectdashtab}
      busy={metricsbusy}
      refresh={refreshdash}
      {openagent}
      opengroup={choose}
      openchannels={() => navigate("channels")}
      openharnesses={() => navigate("harnesses")}
      opentemplates={() => navigate("templates")}
    />
  {:else if surface === "channels"}
    <Channels {store} bind:window={channelspan} groups={data.groups} opengroup={choose} />
  {:else if surface === "harnesses"}
    <Harnesses {harnesses} busy={probing} {reprobe} />
  {:else if surface === "templates"}
    <Templates {store} {data} />
  {:else if detail}
    {@render desk()}
  {:else}
    <Frame>
      <Empty icon="formation" title={busy ? "Loading groups…" : "No groups"} hint="Create a group to begin.">
        <Button label="New Group" icon="plus" kind="primary" disabled={busy} onclick={() => (modal = "group")} />
      </Empty>
    </Frame>
  {/if}
{/snippet}

{#snippet rail()}
  <Rail
    {data}
    {surface}
    active={group?.id}
    agent={focused}
    {busy}
    create={newgroup}
    select={choose}
    inspect={openagent}
    reorder={(ids) => void store.reorderGroups(ids)}
  />
{/snippet}

<Shell {tone} desk rail={surface === "dashboard" ? undefined : rail}>
  {#snippet head()}
    <Header
      {status}
      {busy}
      {surface}
      {navigate}
      {refresh}
      check={store.api ? checkdaemon : undefined}
      hints={() => (hintopen = true)}
      {theme}
      {tone}
      {ontheme}
      inspectctx={store.inspectctx(surface, group, activeagent)}
      {feedbacktargets}
      onfeedback={(anchor, comment, targetid) => store.sendFeedback(anchor, comment, targetid)}
    />
  {/snippet}
  {#snippet main()}
    <Frame mode="desk">
      {#if warning}
        {@render alert()}
      {/if}
      <Upgrade
        daemon={data.daemon}
        busy={upgrading}
        stale={webstale}
        upgrade={trigger}
        cancel={cancelupgrade}
        reload={reloadpage}
      />
      {@render body()}
    </Frame>
    <Create {store} {harnesses} bind:modal id={group?.id} {parentid} select={pick} />
    <Hintmodal {store} hint={data.hint} bind:open={hintopen} />
    <Materialmodal {store} {detail} bind:id={materialid} bind:interactionid={matint} />
    <Dockbar
      {store}
      {detail}
      {data}
      {openagent}
      opengroup={choose}
      oncontinue={continueagent}
      onmaterial={openmaterial}
    />
    <Toast {notes} ondismiss={dismiss} />
  {/snippet}
</Shell>
