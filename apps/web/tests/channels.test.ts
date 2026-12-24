import { render } from "svelte/server";
import { expect, it, vi } from "vitest";
import type { Channelrule, Channelthread, Channelthreadpage, Channelthreadspage } from "@workshop/client";
import Channels from "@/channels/Channels.svelte";
import Mirror from "@/channels/Mirror.svelte";
import Inspector from "@/channels/pane/Inspector.svelte";
import { demooverview } from "@/channels/demo";
import {
  admittedcount,
  attributedturns,
  billabletokens,
  droptone,
  droppedcount,
  ephemeralapplied,
  filteredcount,
  messageapplied,
  messagefailed,
  messagepending,
  messageunknown,
  summaryadmitted,
  summarydropped,
  summaryfiltered,
} from "@/channels/metrics";
import {
  compacttime,
  filtercounts,
  filterpanel,
  filterthreads,
  findmuterule,
  foldtimeline,
  panelcounts,
  prettyraw,
  rawenvelope,
  senderlabel,
  sortthreads,
  threadchattype,
  threadmatches,
  threadnickname,
  threadstatus,
  threadtitle,
  trustlabel,
} from "@/channels/mirror";
import {
  loadthread,
  loadthreads,
  savepersonprofile,
  savethreadprofile,
  togglechannel,
  togglethreadmute,
} from "@/channels/service";
import { Store } from "@/lib/store";

const samplethreads: Channelthread[] = [
  {
    channel_id: "ch1",
    chat_id: "chat_alice",
    chat_type: "p2p",
    peer_name: "Alice Lin",
    peer_open_id: "contact_alice",
    peer_profile: {
      handle: "alice",
      name: "Alice Lin",
      nickname: "Ali",
      pronoun: "she/her",
      role: "Backend",
      domains: ["infra", "api"],
      collaboration_scope: "Releases",
      trust: "verified",
    },
    msg_count: 3,
    security_event_count: 0,
    max_risk_severity: "none",
    muted: false,
    quarantined: false,
    last_at: "2026-12-23T04:00:00Z",
    last_preview: "secret preview text should never render on list card",
    tags: ["hidden-direct-tag"],
  },
  {
    channel_id: "ch1",
    chat_id: "chat_low",
    msg_count: 2,
    security_event_count: 0,
    max_risk_severity: "none",
    muted: false,
    quarantined: false,
    last_at: "2026-12-23T01:00:00Z",
    chat_name: "Low Traffic",
    display_name: "Team Sync",
    chat_type: "group",
    active_live_stage: "reviewing",
    last_preview: "hidden group preview",
    tags: ["ops-hidden"],
    chat_profile: {
      kind: "project",
      purpose: "Release coordination",
      tags: ["mobile"],
      linked_group_id: "grp_1",
      trust: "inferred",
    },
  },
  {
    channel_id: "ch1",
    chat_id: "chat_risk",
    chat_type: "group",
    msg_count: 4,
    security_event_count: 2,
    max_risk_severity: "red",
    muted: false,
    quarantined: false,
    last_at: "2026-12-23T03:00:00Z",
    chat_name: "Risk Alert",
  },
  {
    channel_id: "ch1",
    chat_id: "chat_muted",
    chat_type: "group",
    msg_count: 1,
    security_event_count: 0,
    max_risk_severity: "yellow",
    muted: true,
    quarantined: true,
    last_at: "2026-12-23T02:00:00Z",
    sender_name: "Muted Sender",
  },
];

const samplelist: Channelthreadspage = {
  channel_id: "ch1",
  threads: samplethreads,
  next_cursor: "cur_next_1",
  prev_cursor: "cur_prev_1",
  has_more: true,
};

const samplepage: Channelthreadpage = {
  channel_id: "ch1",
  chat_id: "chat_risk",
  thread_id: "th_1",
  next_cursor: "item_next",
  prev_cursor: "item_prev",
  has_more: true,
  dispatches: [
    {
      id: "disp_1",
      target_group_id: "grp_99",
      target_group_title: "Target Group",
      source_ingress_id: "in_1",
    },
  ],
  security_events: [
    {
      id: "sec_1",
      channel_id: "ch1",
      chat_id: "chat_risk",
      severity: "red",
      event_kind: "cage_block",
      code: "secret_rule",
      summary: "Blocked by outbound guard",
      excerpt_redacted: "[REDACTED]",
      source_ref: "guard:l4",
      created_at: "2026-12-23T03:02:00Z",
    },
  ],
  items: [
    {
      id: "in_1",
      kind: "inbound",
      created_at: "2026-12-23T03:00:00Z",
      chat_id: "chat_risk",
      sender_name: "Peer Alice",
      sender_id: "user-alice",
      active_live_status: { stage: "checking", updated_at: "2026-12-23T03:00:00Z" },
      rendered_text: "hello operator",
      raw_payload_json: '{"ok":true,"nested":{"n":1}}',
      risk_flags: ["yellow:heuristic"],
    },
    {
      id: "out_1",
      kind: "outbound",
      source: "delivery",
      created_at: "2026-12-23T03:01:00Z",
      chat_id: "chat_risk",
      payload_kind: "patch_card",
      external_id: "ext_card_1",
      rendered_text: "Stage one",
      raw_outbound_json: "{not valid json",
    },
    {
      id: "out_2",
      kind: "outbound",
      source: "delivery",
      created_at: "2026-12-23T03:03:00Z",
      chat_id: "chat_risk",
      payload_kind: "patch_card",
      external_id: "ext_card_1",
      rendered_text: "Stage two",
      raw_outbound_json: '{"stage":2}',
    },
    {
      id: "sec_1",
      kind: "security",
      created_at: "2026-12-23T03:02:00Z",
      chat_id: "chat_risk",
      severity: "red",
      event_kind: "cage_block",
      code: "secret_rule",
      summary: "Blocked by outbound guard",
      excerpt_redacted: "[REDACTED]",
      source_ref: "guard:l4",
    },
  ],
};

it("splits direct and group panels and searches hidden CRM fields", () => {
  expect(panelcounts(samplethreads)).toEqual({ p2p: 1, group: 3 });
  expect(threadchattype(samplethreads[0])).toBe("p2p");
  expect(threadchattype(samplethreads[1])).toBe("group");
  expect(filterpanel(samplethreads, "p2p").map((row) => row.chat_id)).toEqual(["chat_alice"]);
  expect(filterpanel(samplethreads, "group").map((row) => row.chat_id)).toEqual([
    "chat_risk",
    "chat_muted",
    "chat_low",
  ]);
  expect(threadmatches(samplethreads[0], "ali")).toBe(true);
  expect(threadmatches(samplethreads[0], "backend")).toBe(true);
  expect(threadmatches(samplethreads[0], "infra")).toBe(true);
  expect(threadmatches(samplethreads[0], "hidden-direct-tag")).toBe(true);
  expect(threadmatches(samplethreads[1], "release coordination")).toBe(true);
  expect(threadmatches(samplethreads[1], "mobile")).toBe(true);
  expect(threadnickname(samplethreads[0])).toBe("Ali");
  expect(threadnickname(samplethreads[1])).toBeNull();
  expect(threadstatus(samplethreads[1])).toEqual({ tone: "accent", icon: "dot", label: "处理中" });
  expect(threadstatus(samplethreads[2])).toEqual({ tone: "danger", icon: "shield", label: "风险告警" });
  expect(threadstatus(samplethreads[3])).toEqual({ tone: "warn", icon: "shield", label: "风险告警" });
  expect(threadstatus({ chat_id: "c_mute", muted: true })).toEqual({ tone: "neutral", icon: "off", label: "已暂停" });
  expect(compacttime("2026-12-23T04:05:00Z", Date.parse("2026-12-23T08:00:00Z"))).toBe("04:05");
  expect(compacttime("2026-12-20T04:05:00Z", Date.parse("2026-12-23T08:00:00Z"))).toBe("12-20");
  expect(trustlabel("verified")).toBe("已校准");
  expect(trustlabel("inferred")).toBe("自动推断");
  expect(trustlabel(null)).toBe("自动推断");
});

it("sorts, filters, formats raw JSON, folds patch cards and extracts envelope metadata", () => {
  expect(sortthreads(samplethreads).map((row) => row.chat_id)).toEqual([
    "chat_alice",
    "chat_risk",
    "chat_muted",
    "chat_low",
  ]);
  expect(filterthreads(samplethreads, "risk").map((row) => row.chat_id)).toEqual(["chat_risk", "chat_muted"]);
  expect(filterthreads(samplethreads, "muted").map((row) => row.chat_id)).toEqual(["chat_muted"]);
  expect(filterthreads(samplethreads, "blocked").map((row) => row.chat_id)).toEqual(["chat_risk"]);
  expect(filtercounts(samplethreads)).toEqual({ all: 4, user: 0, risk: 2, muted: 1, blocked: 1 });
  expect(prettyraw('{"a":1}')).toEqual({ text: '{\n  "a": 1\n}', parsed: true, truncated: false });
  expect(prettyraw(null)).toEqual({ text: "No raw payload recorded.", parsed: false, truncated: false });
  expect(prettyraw("{bad", true)).toEqual({ text: "{bad", parsed: false, truncated: true });

  const folded = foldtimeline(samplepage.items, samplepage.security_events, samplepage.dispatches);
  expect(folded).toHaveLength(3);
  expect(folded[0].item.dispatch_group_id).toBe("grp_99");
  expect(folded[1].stages).toBe(2);
  expect(rawenvelope(folded[0].item).some((row) => row.label === "Dispatch Group" && row.value === "grp_99")).toBe(
    true,
  );
  expect(threadtitle({ chat_id: "c1", chat_type: "p2p", peer_profile: { handle: "a", name: "Alice Lin" } })).toBe(
    "Alice Lin",
  );
  expect(senderlabel({ sender_name: "Peer Alice", sender_id: "user-alice" } as never)).toBe("Peer Alice");

  const rules: Channelrule[] = [
    {
      id: "r1",
      channel_id: "ch1",
      priority: 5,
      enabled: true,
      chat_id: "chat_muted",
      action: { type: "drop_silent" },
      cooldown_secs: 0,
      created_at: "",
      updated_at: "",
    },
  ];
  expect(findmuterule(rules, "chat_muted")?.id).toBe("r1");
  expect(findmuterule(rules, "chat_low")).toBeUndefined();
});

it("loads threads and persists mute, kill-switch and CRM profile mutations", async () => {
  const notices: string[] = [];
  const createdrule: Channelrule = {
    id: "rule_mute_1",
    channel_id: "ch1",
    priority: 5,
    enabled: true,
    chat_id: "chat_risk",
    action: { type: "drop_silent" },
    cooldown_secs: 0,
    created_at: "",
    updated_at: "",
  };
  const overview = demooverview("24h");
  const channel = overview.channels[0];
  const api = {
    listChannelThreads: vi.fn().mockResolvedValue(samplelist),
    getChannelThread: vi.fn().mockResolvedValue(samplepage),
    createChannelRule: vi.fn().mockResolvedValue({ rule: createdrule }),
    deleteChannelRule: vi.fn().mockResolvedValue({ ok: true }),
    pauseChannel: vi.fn().mockResolvedValue({ channel: { ...channel, status: "paused" } }),
    resumeChannel: vi.fn().mockResolvedValue({ channel: { ...channel, status: "connected" } }),
    upsertPerson: vi.fn().mockResolvedValue({ handle: "alice", name: "Alice Lin", nickname: "Ali", trust: "verified" }),
    updateThreadProfile: vi
      .fn()
      .mockResolvedValue({ chat_id: "chat_low", chat_profile: { kind: "review", tags: ["core"], trust: "verified" } }),
  };
  const store = new Store(
    undefined,
    api as never,
    () => {},
    (text) => notices.push(text),
  );

  const threads = await loadthreads(store, "ch1", { chat_type: "p2p", limit: 20, cursor: "cur_0" });
  expect(threads.page.next_cursor).toBe("cur_next_1");
  expect(api.listChannelThreads).toHaveBeenCalledWith("ch1", { chat_type: "p2p", limit: 20, cursor: "cur_0" });

  const detail = await loadthread(store, "ch1", "chat_risk", { order: "desc", cursor: "c1" });
  expect(detail.page?.items).toHaveLength(4);
  expect(detail.page?.has_older).toBe(true);
  expect(detail.page?.retention_days).toBe(14);

  const savedperson = await savepersonprofile(store, { handle: "alice", name: "Alice Lin", nickname: "Ali" });
  expect(savedperson.profile?.trust).toBe("verified");
  expect(api.upsertPerson).toHaveBeenCalledWith({
    handle: "alice",
    name: "Alice Lin",
    nickname: "Ali",
    trust: "verified",
  });

  const savedchat = await savethreadprofile(store, "ch1", "chat_low", { kind: "review", tags: ["core"] });
  expect(savedchat.profile?.kind).toBe("review");
  expect(api.updateThreadProfile).toHaveBeenCalledWith("ch1", "chat_low", {
    kind: "review",
    tags: ["core"],
    trust: "verified",
  });

  const muted = await togglethreadmute(store, "ch1", "chat_risk", []);
  expect(muted?.muted).toBe(true);
  const unmuted = await togglethreadmute(store, "ch1", "chat_risk", muted?.rules ?? []);
  expect(unmuted?.muted).toBe(false);
  const paused = await togglechannel(store, overview, channel);
  expect(paused?.channels[0].status).toBe("paused");
  const resumed = await togglechannel(store, paused ?? overview, paused?.channels[0] ?? channel);
  expect(resumed?.channels[0].status).toBe("connected");
  expect(notices.length).toBeGreaterThanOrEqual(6);

  const broken = new Store(undefined, {
    upsertPerson: vi.fn().mockRejectedValue(new Error("HTTP 500")),
    listChannelThreads: vi.fn().mockRejectedValue(new Error("HTTP 404")),
  } as never);
  expect((await savepersonprofile(broken, { handle: "alice" })).error).toContain("HTTP 500");
  expect((await loadthreads(broken, "ch1")).unavailable).toBe(true);
});

it("renders dual-panel list with zero preview, zero tags and collapsed drawer by default", () => {
  const overview = demooverview("24h");
  const defaulthtml = render(Channels, { props: { initial: overview } }).body;
  expect(defaulthtml).toContain("账号");
  expect(defaulthtml).toContain("群聊");
  expect(defaulthtml).toContain("Example User");
  expect(defaulthtml).toContain("· Ali");
  expect(defaulthtml).toContain("档案");
  expect(defaulthtml).toContain("查看原始报文");
  expect(defaulthtml).toMatch(/aria-label="Channels"[^>]*class="[^"]*\bfill\b/);
  expect(defaulthtml).toMatch(
    /aria-label="会话列表"[\s\S]*?<header\b[^>]*>(?:(?!<\/header>)[\s\S])*?aria-label="会话分组"/,
  );
  expect(defaulthtml).not.toContain("Preview hidden on card");
  expect(defaulthtml).not.toContain("Backend Lead");
  expect(defaulthtml).not.toContain("she/her");
  expect(defaulthtml).not.toContain("暂停此会话自动回复");
  expect(defaulthtml).not.toContain("暂停通道外发");

  const grouplist = render(Mirror, {
    props: {
      channels: overview.channels,
      initialchannel: "ch1",
      initialthreads: samplelist,
      initialpage: samplepage,
      initialpanel: "group",
      initialopen: false,
    },
  }).body;
  expect(grouplist).toContain("Team Sync");
  expect(grouplist).toContain("Risk Alert");
  expect(grouplist).not.toContain("hidden group preview");
  expect(grouplist).not.toContain("ops-hidden");
  expect(grouplist).not.toContain("3 msgs");
  expect(grouplist).not.toContain("2 blocked");
  expect(grouplist).not.toContain("Quarantined");
  expect(grouplist).not.toContain("查看原始报文</header>");
  expect(grouplist).toContain("查看原始报文");
  expect(grouplist).toContain("加载更多");
  expect(grouplist).toContain("上一页");
});

it("renders direct and group CRM drawers with plain-language switches and on-demand raw JSON", () => {
  const overview = demooverview("24h");
  const direct = render(Inspector, {
    props: {
      channel: overview.channels[0],
      activechat: "chat_alice",
      chattype: "p2p",
      title: "Alice Lin",
      peerprofile: samplethreads[0].peer_profile,
      rawopen: false,
      focusedraw: { text: '{"hidden":true}', parsed: true, truncated: false },
    },
  }).body;
  expect(direct).toContain("联系人档案");
  expect(direct).toContain("已校准");
  expect(direct).toContain("姓名");
  expect(direct).toContain("昵称");
  expect(direct).toContain("代词");
  expect(direct).toContain("主责");
  expect(direct).toContain("近期活跃领域");
  expect(direct).toContain("协作备注");
  expect(direct).toContain("暂停此会话自动回复");
  expect(direct).toContain("暂停通道外发");
  expect(direct).not.toContain('"hidden":true');
  expect(direct).not.toContain("Technical details");

  const groupwithraw = render(Inspector, {
    props: {
      channel: overview.channels[0],
      activechat: "chat_low",
      chattype: "group",
      title: "Team Sync",
      chatprofile: samplethreads[1].chat_profile,
      groups: [],
      muted: true,
      paused: true,
      rawopen: true,
      focusedraw: { text: '{\n  "ok": true\n}', parsed: true, truncated: false },
    },
  }).body;
  expect(groupwithraw).toContain("群聊档案");
  expect(groupwithraw).toContain("自动推断");
  expect(groupwithraw).toContain("群类型");
  expect(groupwithraw).toContain("群用途");
  expect(groupwithraw).toContain("后台标签");
  expect(groupwithraw).toContain("关联组");
  expect(groupwithraw).toContain("已暂停，不再自动回复该会话。");
  expect(groupwithraw).toContain("已暂停该通道全部外发消息。");
  expect(groupwithraw).toContain("原始报文");
  expect(groupwithraw).toContain('"ok": true');
  expect(groupwithraw).toContain("复制");
});

it("uses additive channel metrics and legacy fallbacks", () => {
  const overview = demooverview("24h");
  const bot = overview.channels[0];
  expect(admittedcount(bot.funnel)).toBe(28);
  expect(filteredcount(bot.funnel)).toBe(104);
  expect(droppedcount(bot.funnel)).toBe(8);
  expect(summaryadmitted(overview.summary)).toBe(36);
  expect(summaryfiltered(overview.summary)).toBe(163);
  expect(summarydropped(overview.summary)).toBe(31);
  expect(droptone(8)).toBe("danger");
  expect(droptone(0)).toBe("neutral");
  const legacy = {
    ...overview.summary,
    admitted: undefined,
    filtered: undefined,
    dropped: undefined,
    message_deliveries_applied: undefined,
    message_deliveries_pending: undefined,
    message_deliveries_failed: undefined,
    message_deliveries_unknown: undefined,
    ephemeral_deliveries_applied: undefined,
    attributed_billable_tokens: undefined,
    attributed_turns: undefined,
  };
  expect(summaryadmitted(legacy)).toBe(overview.summary.woke_turns);
  expect(summaryfiltered(legacy)).toBe(
    overview.summary.quarantined + overview.summary.handled_zero_token + overview.summary.alert_folded,
  );
  expect(summarydropped(legacy)).toBe(overview.summary.quota_shed + overview.summary.breaker_blocked);
  expect(messageapplied(legacy)).toBe(legacy.deliveries_applied);
  expect(messagepending(legacy)).toBe(legacy.deliveries_pending);
  expect(messagefailed(legacy)).toBe(legacy.deliveries_failed);
  expect(messageunknown(legacy)).toBe(legacy.deliveries_unknown);
  expect(ephemeralapplied(legacy)).toBe(0);
  expect(billabletokens(legacy)).toBe(legacy.attributed_tokens);
  expect(attributedturns(legacy)).toBe(0);
});
