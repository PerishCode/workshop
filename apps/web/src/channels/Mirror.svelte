<script lang="ts">
import type {
  Channeldispatchref,
  Channelmetric,
  Channelrule,
  Channelsecurityevent,
  Channelthread,
  Channelthreadpage,
  Channelthreadspage,
  Chatprofile,
  Chatprofilepatch,
  Group,
  Personprofile,
  Personupsert,
} from "@workshop/client";
import { Button, Card, Empty, Line, Note, Pane, Split, Stack, Tag, Text, Thread } from "@workshop/components";
import type { Store } from "../lib/store";
import * as mirror from "./mirror";
import type { Chattype } from "./mirror";
import Inspector from "./pane/Inspector.svelte";
import Timeline from "./pane/Timeline.svelte";
import Threadfilters from "./pane/Threadfilters.svelte";
import { loadrules, loadthread, loadthreads, savepersonprofile, savethreadprofile, togglethreadmute } from "./service";

let {
  store,
  channels = [],
  groups = [],
  rulesmap = {},
  busyid = "",
  initialchannel,
  initialthreads,
  initialpage,
  initialpanel = "p2p",
  initialopen = false,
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
  initialpanel?: Chattype;
  initialopen?: boolean;
  refreshkey?: number;
  ontoggle?: (channel: Channelmetric) => void;
  opengroup?: (id: string) => void;
  onrules?: (channelid: string, rules: Channelrule[]) => void;
} = $props();

let channelid = $state("");
let chosenpanel = $state<Chattype | null>(null);
let chosendrawer = $state<boolean | null>(null);
let panel = $derived<Chattype>(chosenpanel ?? initialpanel);
let draweropen = $derived<boolean>(chosendrawer ?? initialopen);
let selectedchat = $state("");
let selecteditem = $state("");
let rawopen = $state(false);
let showephemeral = $state(false);
let threadsdata = $state.raw<Channelthreadspage | null>(null);
let pagedata = $state.raw<Channelthreadpage | null>(null);
let localrules = $state<Record<string, Channelrule[]>>({});
let loadinglist = $state(false);
let loadingpage = $state(false);
let mutebusy = $state(false);
let profilesaving = $state(false);
let profileerr = $state("");
let listmsg = $state("");
let pagemsg = $state("");
let threadquery = $state("");
let listseq = 0;
let pageseq = 0;

let defaultchannel = $derived(channels.find((row) => (row.funnel?.ingress_total ?? 0) > 0) ?? channels[0]);
let activeid = $derived(channelid || initialchannel || defaultchannel?.id || "");
let activechannel = $derived(channels.find((row) => row.id === activeid) ?? defaultchannel);
let paused = $derived(activechannel?.status === "paused");
let activerules = $derived(localrules[activeid] ?? rulesmap[activeid] ?? []);
let channeloptions = $derived(channels.map((row) => ({ value: row.id, label: row.name })));
let threadspage = $derived(
  threadsdata ?? initialthreads ?? (!store?.api && activeid ? mirror.demothreads(activeid) : null),
);
let allthreads = $derived(threadspage?.threads ?? []);
let counts = $derived(mirror.panelcounts(allthreads));
let visiblethreads = $derived(mirror.filterpanel(allthreads, panel, threadquery));
let activechat = $derived(
  selectedchat || initialpage?.chat_id || visiblethreads[0]?.chat_id || allthreads[0]?.chat_id || "",
);
let activethread = $derived(allthreads.find((row) => row.chat_id === activechat) ?? null);
let activekind = $derived<Chattype>(activethread ? mirror.threadchattype(activethread) : panel);
let activetitle = $derived(activethread ? mirror.threadtitle(activethread) : activechat || "会话");
let activenick = $derived(activethread ? mirror.threadnickname(activethread) : null);
let muted = $derived(Boolean(activethread?.muted || (activechat && mirror.findmuterule(activerules, activechat))));
let currentpage = $derived(
  pagedata ?? initialpage ?? (!store?.api && activeid && activechat ? mirror.demothread(activeid, activechat) : null),
);
let timeline = $derived(
  mirror.foldtimeline(
    currentpage?.items ?? [],
    currentpage?.security_events ?? [],
    currentpage?.dispatches ?? [],
    showephemeral,
  ),
);
let focusedentry = $derived(timeline.find((entry) => entry.item.id === selecteditem) ?? null);
let focuseditem = $derived(focusedentry?.item ?? null);
let focusedraw = $derived(focuseditem ? mirror.itemraw(focuseditem) : null);

function patchthread(chatid: string, patch: Partial<Channelthread>) {
  const base = threadspage;
  if (!base) return;
  const threads = base.threads.map((row) => (row.chat_id === chatid ? { ...row, ...patch } : row));
  threadsdata = { ...base, threads };
}

async function fetchthreads(id: string, cursor?: string, mode: "init" | "more" = "init") {
  if (!id) return;
  const ticket = ++listseq;
  loadinglist = true;
  listmsg = "";
  const query = threadquery.trim();
  const result = await loadthreads(store, id, {
    limit: 50,
    cursor,
    chat_type: query ? panel : undefined,
    q: query || undefined,
  });
  if (ticket !== listseq) return;
  loadinglist = false;
  if (result.message) listmsg = result.message;
  const prev = threadsdata;
  const threads =
    prev && (mode === "more" || query) ? mirror.mergethreads(prev.threads, result.page.threads) : result.page.threads;
  threadsdata = { ...result.page, threads };
  if (store?.api && !(id in rulesmap) && !(id in localrules)) {
    const found = await loadrules(store, id);
    if (ticket === listseq) {
      localrules = { ...localrules, [id]: found.rules };
      onrules?.(id, found.rules);
    }
  }
}

$effect(() => {
  void threadquery;
  void panel;
  if (!activeid || initialthreads) return;
  const timer = setTimeout(() => void fetchthreads(activeid), 200);
  return () => clearTimeout(timer);
});

async function fetchthread(
  id: string,
  chat: string,
  threadid?: string,
  cursor?: string,
  mode: "init" | "older" | "more" = "init",
) {
  if (!id || !chat) return;
  const ticket = ++pageseq;
  loadingpage = true;
  pagemsg = "";
  const result = await loadthread(store, id, chat, {
    thread_id: threadid,
    limit: 40,
    before: mode === "older" ? cursor : undefined,
    after: mode === "more" ? cursor : undefined,
    include_ephemeral: showephemeral,
  });
  if (ticket !== pageseq) return;
  loadingpage = false;
  if (result.message) pagemsg = result.message;
  if (!result.page) return;
  if (mode === "init" || !pagedata) {
    pagedata = result.page;
    return;
  }
  const items = mirror.mergeitems(pagedata.items, result.page.items, mode === "older");
  const events: Channelsecurityevent[] = mirror.dedupe(pagedata.security_events, result.page.security_events);
  const dispatches: Channeldispatchref[] = mirror.dedupe(pagedata.dispatches ?? [], result.page.dispatches ?? []);
  pagedata = {
    ...result.page,
    items,
    security_events: events,
    dispatches,
    next_cursor: mode === "older" ? pagedata.next_cursor : result.page.next_cursor,
    prev_cursor: mode === "more" ? pagedata.prev_cursor : result.page.prev_cursor,
    has_more: mode === "older" ? pagedata.has_more : result.page.has_more,
    has_older: mode === "more" ? pagedata.has_older : (result.page.has_older ?? Boolean(result.page.prev_cursor)),
    retention_days: result.page.retention_days ?? pagedata.retention_days ?? 14,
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
  patchthread(activechat, { muted: result.muted });
}

async function saveperson(payload: Personupsert) {
  if (!activechat || profilesaving) return;
  const prev = activethread?.peer_profile ?? currentpage?.peer_profile ?? null;
  const prevname = activethread?.peer_name;
  const optimistic: Personprofile = {
    handle: payload.handle ?? prev?.handle ?? "contact",
    name: payload.name ?? prev?.name ?? activetitle,
    nickname: payload.clear_nickname ? null : (payload.nickname ?? null),
    pronoun: payload.pronoun ?? null,
    role: payload.role ?? null,
    domains: payload.domains ?? [],
    collaboration_scope: payload.collaboration_scope ?? null,
    feishu_open_id: payload.feishu_open_id ?? prev?.feishu_open_id ?? null,
    feishu_p2p_chat_id: payload.feishu_p2p_chat_id ?? prev?.feishu_p2p_chat_id ?? activechat,
    trust: "verified",
  };
  profilesaving = true;
  profileerr = "";
  patchthread(activechat, { peer_profile: optimistic, peer_name: optimistic.name });
  const result = await savepersonprofile(store, payload);
  profilesaving = false;
  if (!result.profile) {
    patchthread(activechat, { peer_profile: prev, peer_name: prevname });
    profileerr = result.error ?? "保存联系人档案失败。";
    return;
  }
  patchthread(activechat, { peer_profile: result.profile, peer_name: result.profile.name });
}

async function savechat(payload: Chatprofilepatch) {
  if (!activeid || !activechat || profilesaving) return;
  const prev = activethread?.chat_profile ?? currentpage?.chat_profile ?? null;
  const prevtags = activethread?.tags;
  const optimistic: Chatprofile = {
    kind: payload.kind ?? null,
    purpose: payload.purpose ?? null,
    tags: payload.tags ?? [],
    linked_group_id: payload.linked_group_id ?? null,
    trust: "verified",
  };
  profilesaving = true;
  profileerr = "";
  patchthread(activechat, { chat_profile: optimistic, tags: optimistic.tags });
  const result = await savethreadprofile(store, activeid, activechat, payload);
  profilesaving = false;
  if (!result.profile) {
    patchthread(activechat, { chat_profile: prev, tags: prevtags });
    profileerr = result.error ?? "保存群聊档案失败。";
    return;
  }
  patchthread(activechat, { chat_profile: result.profile, tags: result.profile.tags ?? [] });
}

function opendrawer(raw = false) {
  rawopen = raw;
  chosendrawer = true;
}

function inspectraw(id: string) {
  selecteditem = id;
  rawopen = true;
  chosendrawer = true;
}

function selectchat(chatid: string) {
  selectedchat = chatid;
  selecteditem = "";
  rawopen = false;
  profileerr = "";
  pagedata = null;
}

function loadbound(mode: "older" | "more"): Promise<void> {
  const cursor = mode === "older" ? currentpage?.prev_cursor : currentpage?.next_cursor;
  if (!cursor) return Promise.resolve();
  return fetchthread(activeid, activechat, activethread?.thread_id ?? undefined, cursor, mode);
}

$effect(() => {
  void refreshkey;
  if (initialpage || !activeid || !activechat) return;
  void fetchthread(activeid, activechat, activethread?.thread_id ?? undefined);
});
</script>

{#snippet rowhead(title: string, nick: string | null)}
  <Line gap="0.25rem">
    <Text kind="heading" as="span" clamp>{title}</Text>
    {#if nick}
      <Text kind="muted" as="span" nowrap>· {nick}</Text>
    {/if}
  </Line>
{/snippet}

{#snippet rowtail(thread: Channelthread)}
  {@const status = mirror.threadstatus(thread)}
  {@const stamp = mirror.compacttime(thread.last_at)}
  <Line gap="0.25rem" shrink={false}>
    <Tag tone={status.tone} icon={status.icon} title={status.label} />
    {#if stamp}
      <Text kind="muted" as="span" nowrap>{stamp}</Text>
    {/if}
  </Line>
{/snippet}

{#snippet threadrow(thread: Channelthread)}
  {@const status = mirror.threadstatus(thread)}
  {@const title = mirror.threadtitle(thread)}
  {@const nick = mirror.threadnickname(thread)}
  <Card
    compact
    active={thread.chat_id === activechat}
    mark={status.tone}
    label={`打开会话 ${title}`}
    onclick={() => selectchat(thread.chat_id)}
  >
    <Line justify="space-between" gap="0.4rem">
      {@render rowhead(title, nick)}
      {@render rowtail(thread)}
    </Line>
  </Card>
{/snippet}

{#snippet threadlist()}
  <Stack gap="0.35rem">
    {#each visiblethreads as thread (`${thread.chat_id}::${thread.thread_id ?? ""}`)}
      {@render threadrow(thread)}
    {/each}
  </Stack>
{/snippet}

{#snippet sidehead()}
  <Threadfilters
    {channeloptions}
    {activeid}
    bind:query={threadquery}
    {panel}
    {counts}
    onpanel={(next) => {
      chosenpanel = next;
      selectedchat = selecteditem = profileerr = "";
      rawopen = false;
      pagedata = null;
    }}
    onchannel={(next) => {
      channelid = next;
      selectedchat = selecteditem = profileerr = "";
      rawopen = false;
      threadsdata = pagedata = null;
    }}
  />
{/snippet}

{#snippet sidepane()}
  <Pane label="会话列表" skin="panel" head={sidehead}>
    {#if listmsg}
      <Note tone="warn">{listmsg}</Note>
    {/if}
    {#if visiblethreads.length}
      {@render threadlist()}
    {:else}
      <Empty icon="channel" title="暂无匹配会话" hint="请切换账号/群聊分组或调整搜索关键词。" />
    {/if}
    {#if threadspage?.has_more && threadspage.next_cursor}
      <Button
        size="sm"
        label="加载更多"
        busy={loadinglist}
        onclick={() => void fetchthreads(activeid, threadspage.next_cursor ?? undefined, "more")}
      />
    {/if}
    {#if threadspage?.prev_cursor}
      <Button
        size="sm"
        label="上一页"
        busy={loadinglist}
        onclick={() => void fetchthreads(activeid, threadspage.prev_cursor ?? undefined, "init")}
      />
    {/if}
  </Pane>
{/snippet}

{#snippet centerhead()}
  <Line justify="space-between" gap="0.5rem">
    <Line gap="0.35rem">
      <Button
        size="sm"
        kind="ghost"
        label={activenick ? `${activetitle} · ${activenick}` : activetitle}
        onclick={() => opendrawer(false)}
      />
      {#if muted}
        <Tag tone="warn">已暂停</Tag>
      {/if}
    </Line>
    <Button
      size="sm"
      icon="panel"
      label="档案"
      expanded={draweropen}
      onclick={() => ((chosendrawer = !draweropen), draweropen ? (rawopen = false) : undefined)}
    />
  </Line>
{/snippet}

{#snippet timelinebody()}
  <Timeline
    entries={timeline}
    {groups}
    focusedid={focuseditem?.id ?? ""}
    hasolder={Boolean(currentpage?.has_older ?? currentpage?.prev_cursor)}
    retentiondays={currentpage?.retention_days ?? 14}
    {showephemeral}
    onselect={(id) => (selecteditem = id)}
    oninspectraw={inspectraw}
    ontoggleephemeral={toggleephemeral}
    {opengroup}
  />
{/snippet}

{#snippet centerpane()}
  <Pane label="会话时间线" skin="ground" flow="fill" head={centerhead}>
    {#if pagemsg}
      <Note tone="warn">{pagemsg}</Note>
    {/if}
    {#if timeline.length}
      <Thread
        key={`${activeid}:${activechat}:${activethread?.thread_id ?? ""}`}
        hasolder={Boolean((currentpage?.has_older ?? currentpage?.prev_cursor) && currentpage?.prev_cursor)}
        loadingolder={loadingpage}
        hasnewer={Boolean(currentpage?.has_more && currentpage.next_cursor)}
        loadingnewer={loadingpage}
        olderlabel="加载更早消息"
        newerlabel="加载更多消息"
        onolder={() => loadbound("older")}
        onnewer={() => loadbound("more")}
        children={timelinebody}
      />
    {:else}
      <Empty icon="channel" title="暂无消息" hint="请选择其他会话或刷新查看最新事件。" />
    {/if}
  </Pane>
{/snippet}

{#snippet inspectorpane()}
  <Inspector
    channel={activechannel}
    {groups}
    {activechat}
    chattype={activekind}
    title={activetitle}
    peeropen={activethread?.peer_open_id ?? ""}
    {paused}
    {muted}
    {busyid}
    {mutebusy}
    saving={profilesaving}
    {profileerr}
    {rawopen}
    {focusedraw}
    peerprofile={activethread?.peer_profile ?? currentpage?.peer_profile ?? null}
    chatprofile={activethread?.chat_profile ?? currentpage?.chat_profile ?? null}
    {ontoggle}
    onmute={() => void togglemute()}
    onclose={() => ((chosendrawer = false), (rawopen = false))}
    oncloseraw={() => (rawopen = false)}
    onsaveperson={(payload) => void saveperson(payload)}
    onsavechat={(payload) => void savechat(payload)}
  />
{/snippet}

<Split label="Channels CRM mirror" open={draweropen} sidebar={sidepane} aside={inspectorpane}>
  {@render centerpane()}
</Split>
