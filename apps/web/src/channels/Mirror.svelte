<script lang="ts">
import type {
  Channeldispatchref,
  Channelmetric,
  Channelrule,
  Channelsecurityevent,
  Channelthread,
  Channelthreadpage,
  Channelthreadspage,
  Group,
} from "@workshop/client";
import { Button, Card, Empty, Line, Note, Pane, Pick, Segment, Split, Stack, Tag, Text } from "@workshop/components";
import type { Store } from "../lib/store";
import * as mirror from "./mirror";
import type { Threadfilter, Viewmode } from "./mirror";
import Inspector from "./pane/Inspector.svelte";
import Timeline from "./pane/Timeline.svelte";
import { actorkind, isuserthread, livelabel, livestatus, profilepill, profiletitle } from "./pane/status";
import { loadrules, loadthread, loadthreads, togglethreadmute } from "./service";

let {
  store,
  channels = [],
  groups = [],
  rulesmap = {},
  busyid = "",
  initialchannel,
  initialthreads,
  initialpage,
  initialfilter = "all",
  initialmode = "rendered",
  initialopen = true,
  refreshkey = 0,
  ontoggle,
  opengroup,
  onrules,
}: {
  store?: Store;
  channels?: Channelmetric[];
  groups?: Group[];
  rulesmap?: Record<string, Channelrule[]>;
  busyid?: string;
  initialchannel?: string;
  initialthreads?: Channelthreadspage;
  initialpage?: Channelthreadpage;
  initialfilter?: Threadfilter;
  initialmode?: Viewmode;
  initialopen?: boolean;
  refreshkey?: number;
  ontoggle?: (channel: Channelmetric) => void;
  opengroup?: (id: string) => void;
  onrules?: (channelid: string, rules: Channelrule[]) => void;
} = $props();

let channelid = $state("");
let chosenfilter = $state<Threadfilter | null>(null);
let chosenmode = $state<Viewmode | null>(null);
let chosendrawer = $state<boolean | null>(null);
let filter = $derived<Threadfilter>(chosenfilter ?? initialfilter);
let viewmode = $derived<Viewmode>(chosenmode ?? initialmode);
let draweropen = $derived<boolean>(chosendrawer ?? initialopen);
let selectedchat = $state("");
let selecteditem = $state("");
let showephemeral = $state(false);
let seenuserchats = $state<Record<string, true>>({});
let itemmodes = $state<Record<string, Viewmode>>({});
let threadsdata = $state.raw<Channelthreadspage | null>(null);
let pagedata = $state.raw<Channelthreadpage | null>(null);
let localrules = $state<Record<string, Channelrule[]>>({});
let loadinglist = $state(false);
let loadingpage = $state(false);
let mutebusy = $state(false);
let listmsg = $state("");
let pagemsg = $state("");
let listseq = 0;
let pageseq = 0;

let activeid = $derived(channelid || initialchannel || channels[0]?.id || "");
let activechannel = $derived(channels.find((row) => row.id === activeid) ?? channels[0]);
let paused = $derived(activechannel?.status === "paused");
let activerules = $derived(localrules[activeid] ?? rulesmap[activeid] ?? []);
let channeloptions = $derived(channels.map((row) => ({ value: row.id, label: row.name })));

let threadspage = $derived(
  threadsdata ?? initialthreads ?? (!store?.api && activeid ? mirror.demothreads(activeid) : null),
);
let allthreads = $derived(threadspage?.threads ?? []);
let activechat = $derived(
  selectedchat ||
    initialpage?.chat_id ||
    (filter === "user" ? "" : mirror.filterthreads(allthreads, filter)[0]?.chat_id) ||
    allthreads[0]?.chat_id ||
    "",
);
let activethread = $derived(allthreads.find((row) => row.chat_id === activechat) ?? null);
let muted = $derived(Boolean(activethread?.muted || (activechat && mirror.findmuterule(activerules, activechat))));

let currentpage = $derived(
  pagedata ?? initialpage ?? (!store?.api && activeid && activechat ? mirror.demothread(activeid, activechat) : null),
);
let userchats = $derived.by(() => {
  const next = new Set(Object.keys(seenuserchats));
  const hasuser = (currentpage?.items ?? []).some((item) => item.kind === "outbound" && actorkind(item) === "user");
  if (activechat && hasuser) next.add(activechat);
  return next;
});
let counts = $derived(mirror.filtercounts(allthreads, userchats));
let visiblethreads = $derived(mirror.filterthreads(allthreads, filter, userchats));
let timeline = $derived(
  mirror.foldtimeline(
    currentpage?.items ?? [],
    currentpage?.security_events ?? [],
    currentpage?.dispatches ?? [],
    showephemeral,
  ),
);
let focusedentry = $derived(timeline.find((entry) => entry.item.id === selecteditem) ?? timeline[0] ?? null);
let focuseditem = $derived(focusedentry?.item ?? null);
let focusedraw = $derived(focuseditem ? mirror.itemraw(focuseditem) : null);
let envelope = $derived(focuseditem ? mirror.rawenvelope(focuseditem) : []);

function setitemmode(id: string, next: string) {
  if (next !== "rendered" && next !== "raw") return;
  itemmodes = { ...itemmodes, [id]: next };
}

function setviewmode(next: string) {
  if (next === "rendered" || next === "raw") chosenmode = next;
}

function dedupe<T extends { id: string }>(left: T[], right: T[]): T[] {
  const seen = new Set<string>();
  const out: T[] = [];
  for (const row of [...left, ...right]) {
    if (seen.has(row.id)) continue;
    seen.add(row.id);
    out.push(row);
  }
  return out;
}

function pickchannel(next?: string) {
  if (!next || next === activeid) return;
  channelid = next;
  selectedchat = "";
  selecteditem = "";
  threadsdata = null;
  pagedata = null;
}

function pickthread(thread: Channelthread) {
  if (thread.chat_id === activechat && pagedata) return;
  selectedchat = thread.chat_id;
  selecteditem = "";
  pagedata = null;
}

async function fetchthreads(id: string, cursor?: string, mode: "init" | "more" = "init") {
  if (!id) return;
  const ticket = ++listseq;
  loadinglist = true;
  listmsg = "";
  const result = await loadthreads(store, id, { limit: 50, cursor });
  if (ticket !== listseq) return;
  loadinglist = false;
  if (result.message) listmsg = result.message;
  const prev = threadsdata;
  const threads =
    mode === "more" && prev ? mirror.mergethreads(prev.threads, result.page.threads) : result.page.threads;
  threadsdata = { ...result.page, threads };
  if (store?.api && !(id in rulesmap) && !(id in localrules)) {
    const found = await loadrules(store, id);
    if (ticket === listseq) {
      localrules = { ...localrules, [id]: found.rules };
      onrules?.(id, found.rules);
    }
  }
}

async function fetchthread(
  id: string,
  chat: string,
  threadid?: string,
  cursor?: string,
  order: "asc" | "desc" = "asc",
  mode: "init" | "older" | "more" = "init",
) {
  if (!id || !chat) return;
  const ticket = ++pageseq;
  loadingpage = true;
  pagemsg = "";
  const result = await loadthread(store, id, chat, {
    thread_id: threadid,
    limit: 50,
    cursor,
    order,
    include_ephemeral: showephemeral,
  });
  if (ticket !== pageseq) return;
  loadingpage = false;
  if (result.message) pagemsg = result.message;
  if (!result.page) return;
  if (result.page.items.some((item) => item.kind === "outbound" && actorkind(item) === "user")) {
    seenuserchats = { ...seenuserchats, [chat]: true };
  }
  if (mode === "init" || !pagedata) {
    pagedata = result.page;
    return;
  }
  const items = mirror.mergeitems(pagedata.items, result.page.items, mode === "older");
  const events: Channelsecurityevent[] = dedupe(pagedata.security_events, result.page.security_events);
  const dispatches: Channeldispatchref[] = dedupe(pagedata.dispatches ?? [], result.page.dispatches ?? []);
  pagedata = {
    ...result.page,
    items,
    security_events: events,
    dispatches,
    next_cursor: mode === "older" ? pagedata.next_cursor : result.page.next_cursor,
    prev_cursor: mode === "more" ? pagedata.prev_cursor : result.page.prev_cursor,
    has_more: mode === "older" ? pagedata.has_more : result.page.has_more,
  };
}

function toggleephemeral() {
  showephemeral = !showephemeral;
  pagedata = null;
  if (activeid && activechat) void fetchthread(activeid, activechat, activethread?.thread_id ?? undefined);
}

async function togglemute() {
  if (!activeid || !activechat || mutebusy) return;
  mutebusy = true;
  const result = await togglethreadmute(store, activeid, activechat, activerules);
  mutebusy = false;
  if (!result) return;
  localrules = { ...localrules, [activeid]: result.rules };
  onrules?.(activeid, result.rules);
  if (!threadsdata) return;
  const updated = threadsdata.threads.map((row) =>
    row.chat_id === activechat ? { ...row, muted: result.muted } : row,
  );
  threadsdata = { ...threadsdata, threads: updated };
}

function loadolder() {
  if (!currentpage?.prev_cursor) return;
  void fetchthread(
    activeid,
    activechat,
    activethread?.thread_id ?? undefined,
    currentpage.prev_cursor,
    "desc",
    "older",
  );
}

function loadmore() {
  if (!currentpage?.next_cursor) return;
  void fetchthread(activeid, activechat, activethread?.thread_id ?? undefined, currentpage.next_cursor, "asc", "more");
}

$effect(() => {
  void refreshkey;
  if (initialthreads || !activeid) return;
  void fetchthreads(activeid);
});

$effect(() => {
  void refreshkey;
  if (initialpage || !activeid || !activechat) return;
  void fetchthread(activeid, activechat, activethread?.thread_id ?? undefined);
});
</script>

{#snippet threadtags(thread: Channelthread)}
  {@const count = thread.message_count ?? thread.msg_count}
  <Line flow="fold" gap="0.25rem">
    {#if count !== undefined}
      <Tag>{count} msgs</Tag>
    {/if}
    {#if isuserthread(thread, userchats)}
      <Tag tone="warn" dot>{(thread.user_actor_count ?? 0) > 0 ? `${thread.user_actor_count} user` : "User"}</Tag>
    {/if}
    {#if (thread.security_event_count ?? 0) > 0}
      <Tag tone="danger">{thread.security_event_count} blocked</Tag>
    {/if}
    {#if thread.max_risk_severity && thread.max_risk_severity !== "none"}
      <Tag tone={mirror.severitytone(thread.max_risk_severity)}>{thread.max_risk_severity}</Tag>
    {/if}
    {#if thread.quarantined}
      <Tag tone="warn">Quarantined</Tag>
    {/if}
    {#if thread.muted}
      <Tag tone="neutral">Muted</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet threadheading(thread: Channelthread, pill: string | null)}
  {#if pill}
    <Line flow="fold" gap="0.3rem">
      <Text kind="heading" as="span">{mirror.threadtitle(thread)}</Text>
      <Tag tone="neutral" title={profiletitle(thread.peer_profile) ?? undefined}>{pill}</Tag>
    </Line>
  {:else}
    <Text kind="heading" as="span">{mirror.threadtitle(thread)}</Text>
  {/if}
{/snippet}

{#snippet threadrow(thread: Channelthread)}
  {@const live = livestatus(thread)}
  {@const pill = profilepill(thread.peer_profile)}
  <Card
    compact
    active={thread.chat_id === activechat}
    mark={mirror.severitytone(thread.max_risk_severity)}
    label={`Open thread ${mirror.threadtitle(thread)}`}
    onclick={() => pickthread(thread)}
  >
    <Line flow="fold" justify="space-between" gap="0.3rem">
      {@render threadheading(thread, pill)}
      {#if live}
        <Tag tone="accent" dot pulse>{livelabel(live)}</Tag>
      {/if}
    </Line>
    <Text kind="muted">{mirror.threadsubtitle(thread)}</Text>
    {#if thread.last_preview}
      <Text kind="muted">{thread.last_preview}</Text>
    {/if}
    {@render threadtags(thread)}
  </Card>
{/snippet}

{#snippet filterpills()}
  <Line flow="fold" gap="0.25rem">
    {#each mirror.filteroptions as opt (opt.value)}
      <Button
        size="sm"
        kind={filter === opt.value ? "primary" : "secondary"}
        label={`${opt.label} (${counts[opt.value]})`}
        onclick={() => (chosenfilter = opt.value)}
      />
    {/each}
  </Line>
{/snippet}

{#snippet sidehead()}
  <Stack gap="0.45rem">
    {#if channeloptions.length > 1}
      <Pick label="Channel" options={channeloptions} bind:value={() => activeid, pickchannel} />
    {/if}
    {@render filterpills()}
  </Stack>
{/snippet}

{#snippet threadlist()}
  <Stack gap="0.4rem">
    {#each visiblethreads as thread (`${thread.chat_id}::${thread.thread_id ?? ""}`)}
      {@render threadrow(thread)}
    {/each}
  </Stack>
{/snippet}

{#snippet sidepane()}
  <Pane label="Channel threads" skin="panel" head={sidehead}>
    {#if listmsg}
      <Note tone="warn">{listmsg}</Note>
    {/if}
    {#if visiblethreads.length}
      {@render threadlist()}
    {:else}
      <Empty icon="channel" title="No matching threads" hint="Try switching the filter pill or refreshing." />
    {/if}
    {#if threadspage?.has_more && threadspage.next_cursor}
      <Button
        size="sm"
        label="Load more"
        busy={loadinglist}
        onclick={() => void fetchthreads(activeid, threadspage.next_cursor ?? undefined, "more")}
      />
    {/if}
    {#if threadspage?.prev_cursor}
      <Button
        size="sm"
        label="Previous"
        busy={loadinglist}
        onclick={() => void fetchthreads(activeid, threadspage.prev_cursor ?? undefined, "init")}
      />
    {/if}
  </Pane>
{/snippet}

{#snippet centertitle()}
  {@const pill = profilepill(activethread?.peer_profile)}
  <Line flow="fold" gap="0.35rem">
    <Text kind="heading" as="span">{activethread ? mirror.threadtitle(activethread) : activechat || "Timeline"}</Text>
    {#if pill}
      <Tag tone="neutral" title={profiletitle(activethread?.peer_profile) ?? undefined}>{pill}</Tag>
    {/if}
    {#if muted}
      <Tag tone="warn">Muted</Tag>
    {/if}
    {#if activethread?.quarantined}
      <Tag tone="warn">Quarantined</Tag>
    {/if}
  </Line>
{/snippet}

{#snippet centerhead()}
  <Line flow="fold" justify="space-between" gap="0.5rem">
    <Stack gap="0.15rem">
      {@render centertitle()}
      {#if activechat}
        <Text kind="mono">{activethread ? mirror.threadsubtitle(activethread) : activechat}</Text>
      {/if}
    </Stack>
    <Line flow="fold" gap="0.35rem">
      <Segment label="Thread view mode" options={mirror.modeoptions} bind:value={() => viewmode, setviewmode} />
      <Button
        size="sm"
        icon="panel"
        label={draweropen ? "Hide Inspector" : "Inspector"}
        onclick={() => (chosendrawer = !draweropen)}
      />
    </Line>
  </Line>
{/snippet}

{#snippet centerpane()}
  <Pane label="Conversation timeline" skin="ground" head={centerhead}>
    {#if pagemsg}
      <Note tone="warn">{pagemsg}</Note>
    {/if}
    {#if currentpage?.prev_cursor}
      <Button size="sm" label="Load older" busy={loadingpage} onclick={loadolder} />
    {/if}
    {#if timeline.length}
      <Timeline
        entries={timeline}
        {groups}
        focusedid={focuseditem?.id ?? ""}
        {viewmode}
        {itemmodes}
        onselect={(id) => (selecteditem = id)}
        oninspect={(id) => ((selecteditem = id), (chosendrawer = true))}
        onmode={setitemmode}
        {opengroup}
      />
    {:else}
      <Empty
        icon="channel"
        title="No messages in thread"
        hint="Select another thread or refresh to inspect new events."
      />
    {/if}
    {#if currentpage?.has_more && currentpage.next_cursor}
      <Button size="sm" label="Load more" busy={loadingpage} onclick={loadmore} />
    {/if}
  </Pane>
{/snippet}

{#snippet inspectorpane()}
  <Inspector
    channel={activechannel}
    {activechat}
    {paused}
    {muted}
    {busyid}
    {mutebusy}
    {envelope}
    {focusedraw}
    peerprofile={activethread?.peer_profile ?? null}
    senderprofile={focuseditem?.sender_profile ?? null}
    sealedsecrets={focuseditem?.sealed_secrets ?? []}
    {showephemeral}
    {ontoggle}
    onmute={() => void togglemute()}
    ontoggleephemeral={toggleephemeral}
  />
{/snippet}

<Split label="Channels glass-box mirror" open={draweropen} sidebar={sidepane} aside={inspectorpane}>
  {@render centerpane()}
</Split>
