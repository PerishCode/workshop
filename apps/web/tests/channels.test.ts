import { render } from "svelte/server";
import { expect, it, vi } from "vitest";
import type { Channelrule, Channelthread, Channelthreadpage, Channelthreadspage } from "@workshop/client";
import Channels from "@/channels/Channels.svelte";
import Mirror from "@/channels/Mirror.svelte";
import Inspector from "@/channels/pane/Inspector.svelte";
import { demooverview } from "@/channels/demo";
import {
  filtercounts,
  filterthreads,
  findmuterule,
  foldtimeline,
  prettyraw,
  rawenvelope,
  senderlabel,
  sortthreads,
  threadtitle,
} from "@/channels/mirror";
import { loadthread, loadthreads, togglechannel, togglethreadmute } from "@/channels/service";
import { Store } from "@/lib/store";

const samplethreads: Channelthread[] = [
  {
    channel_id: "ch1",
    chat_id: "oc_low",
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
  },
  {
    channel_id: "ch1",
    chat_id: "oc_risk",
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
    chat_id: "oc_muted",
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
  chat_id: "oc_risk",
  thread_id: "om_t1",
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
      chat_id: "oc_risk",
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
      chat_id: "oc_risk",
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
      chat_id: "oc_risk",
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
      chat_id: "oc_risk",
      payload_kind: "patch_card",
      external_id: "ext_card_1",
      rendered_text: "Stage two",
      raw_outbound_json: '{"stage":2}',
    },
    {
      id: "out_bad",
      kind: "outbound",
      source: "draft",
      created_at: "2026-12-23T03:04:00Z",
      chat_id: "oc_risk",
      rendered_text: "Fallback draft",
      raw_outbound_json: "{not valid json",
    },
    {
      id: "sec_1",
      kind: "security",
      created_at: "2026-12-23T03:02:00Z",
      chat_id: "oc_risk",
      severity: "red",
      event_kind: "cage_block",
      code: "secret_rule",
      summary: "Blocked by outbound guard",
      excerpt_redacted: "[REDACTED]",
      source_ref: "guard:l4",
    },
  ],
};

it("sorts, filters, formats raw JSON, folds patch cards and extracts envelope metadata", () => {
  expect(sortthreads(samplethreads).map((row) => row.chat_id)).toEqual(["oc_risk", "oc_muted", "oc_low"]);
  expect(filterthreads(samplethreads, "risk").map((row) => row.chat_id)).toEqual(["oc_risk", "oc_muted"]);
  expect(filterthreads(samplethreads, "muted").map((row) => row.chat_id)).toEqual(["oc_muted"]);
  expect(filterthreads(samplethreads, "blocked").map((row) => row.chat_id)).toEqual(["oc_risk"]);
  expect(filtercounts(samplethreads)).toEqual({ all: 3, user: 0, risk: 2, muted: 1, blocked: 1 });

  expect(prettyraw('{"a":1}')).toEqual({ text: '{\n  "a": 1\n}', parsed: true, truncated: false });
  expect(prettyraw(null)).toEqual({ text: "No raw payload recorded.", parsed: false, truncated: false });
  expect(prettyraw("{bad", true)).toEqual({ text: "{bad", parsed: false, truncated: true });

  const folded = foldtimeline(samplepage.items, samplepage.security_events, samplepage.dispatches);
  expect(folded).toHaveLength(4);
  expect(folded[0].item.dispatch_group_id).toBe("grp_99");
  expect(folded[1].item.kind).toBe("outbound");
  expect(folded[1].stages).toBe(2);
  expect(folded[1].item.id).toBe("out_2");
  expect(folded[2].item.kind).toBe("security");
  expect(folded[3].item.id).toBe("out_bad");
  expect(rawenvelope(folded[0].item).some((row) => row.label === "Dispatch Group" && row.value === "grp_99")).toBe(
    true,
  );
  const rules: Channelrule[] = [
    {
      id: "r1",
      channel_id: "ch1",
      priority: 5,
      enabled: true,
      chat_id: "oc_muted",
      action: { type: "drop_silent" },
      cooldown_secs: 0,
      created_at: "",
      updated_at: "",
    },
  ];
  expect(findmuterule(rules, "oc_muted")?.id).toBe("r1");
  expect(findmuterule(rules, "oc_low")).toBeUndefined();
});

it("prioritizes human names and keeps ephemeral progress compact", () => {
  expect(
    threadtitle({
      chat_id: "chat-100",
      chat_type: "p2p",
      display_name: "Peer Display",
      peer_name: "Peer Alice",
      chat_name: "Ignored Group",
    }),
  ).toBe("Peer Display");
  expect(threadtitle({ chat_id: "chat-101", chat_type: "p2p", peer_name: "Peer Alice" })).toBe("Peer Alice");
  expect(threadtitle({ chat_id: "chat-102", chat_type: "group", chat_name: "Team Sync" })).toBe("Team Sync");
  expect(threadtitle({ chat_id: "chat-103", chat_type: "group", chat_name: "  " })).toBe("chat-103");
  expect(senderlabel({ sender_name: "Peer Alice", sender_id: "user-alice" } as never)).toBe("Peer Alice");

  const items = [
    {
      id: "message-1",
      kind: "inbound" as const,
      active_live_status: { stage: "reviewing", updated_at: "2026-12-23T03:00:00Z" },
      delivery_kind: "message" as const,
      created_at: "2026-12-23T03:00:00Z",
    },
    {
      id: "status-1",
      kind: "outbound" as const,
      delivery_kind: "ephemeral_status" as const,
      created_at: "2026-12-23T03:01:00Z",
    },
    {
      id: "message-2",
      kind: "outbound" as const,
      delivery_kind: "message" as const,
      live_stages_count: 2,
      live_stages: ["queued", "sent"],
      created_at: "2026-12-23T03:02:00Z",
    },
  ];
  expect(foldtimeline(items).map((entry) => entry.item.id)).toEqual(["message-1", "message-2"]);
  expect(foldtimeline(items)[1].item.live_stages_count).toBe(2);
  expect(foldtimeline(items, [], [], true)).toHaveLength(3);
});

it("loads paginated threads and executes mute and kill-switch mutations", async () => {
  const notices: string[] = [];
  const createdrule: Channelrule = {
    id: "rule_mute_1",
    channel_id: "ch1",
    priority: 5,
    enabled: true,
    chat_id: "oc_risk",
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
  };
  const store = new Store(
    undefined,
    api as never,
    () => {},
    (text) => notices.push(text),
  );

  const threads = await loadthreads(store, "ch1", { limit: 20, cursor: "cur_0" });
  expect(threads.page.next_cursor).toBe("cur_next_1");
  expect(threads.page.prev_cursor).toBe("cur_prev_1");
  expect(threads.page.has_more).toBe(true);
  expect(api.listChannelThreads).toHaveBeenCalledWith("ch1", { limit: 20, cursor: "cur_0" });

  const detail = await loadthread(store, "ch1", "oc_risk", { order: "desc", cursor: "c1" });
  expect(detail.page?.items).toHaveLength(5);
  expect(api.getChannelThread).toHaveBeenCalledWith("ch1", "oc_risk", {
    order: "desc",
    cursor: "c1",
  });

  const muted = await togglethreadmute(store, "ch1", "oc_risk", []);
  expect(muted?.muted).toBe(true);
  expect(api.createChannelRule).toHaveBeenCalled();

  const unmuted = await togglethreadmute(store, "ch1", "oc_risk", muted?.rules ?? []);
  expect(unmuted?.muted).toBe(false);
  expect(api.deleteChannelRule).toHaveBeenCalledWith("ch1", "rule_mute_1");

  const paused = await togglechannel(store, overview, channel);
  expect(paused?.channels[0].status).toBe("paused");
  const resumed = await togglechannel(store, paused ?? overview, paused?.channels[0] ?? channel);
  expect(resumed?.channels[0].status).toBe("connected");
  expect(notices.length).toBeGreaterThanOrEqual(4);

  const missing = new Store(undefined, {
    listChannelThreads: vi.fn().mockRejectedValue(new Error("HTTP 404")),
  } as never);
  const fallback = await loadthreads(missing, "ch1");
  expect(fallback.unavailable).toBe(true);
});

it("renders channels mirror with filters, fold stages, security banner, raw JSON and controls", () => {
  const overview = demooverview("24h");
  const defaulthtml = render(Channels, { props: { initial: overview } }).body;
  expect(defaulthtml).toContain("Mirror");
  expect(defaulthtml).toContain("Telemetry");
  expect(defaulthtml).toContain("Inspector");
  expect(defaulthtml).toContain("Mute this chat");
  expect(defaulthtml).toContain("Bot replies normally in this chat.");
  expect(defaulthtml).toContain("Mute chat");
  expect(defaulthtml).toContain("Emergency stop bot");
  expect(defaulthtml).toContain("Applies to all chats on this bot. Click to stop all outgoing replies immediately.");
  expect(defaulthtml).toContain("Stop all replies");
  expect(defaulthtml).toContain("Show progress cards");
  expect(defaulthtml).toContain("Include temporary 'in progress' status cards in the timeline");
  expect(defaulthtml).toContain("Select any message to inspect details.");
  expect(defaulthtml).toContain("Technical details (Raw JSON)");
  expect(defaulthtml).not.toContain("No item selected");
  expect(defaulthtml).not.toContain("Channel Outbound Kill-Switch");
  expect(defaulthtml).not.toContain("Ephemeral status");

  const html = render(Mirror, {
    props: {
      channels: overview.channels,
      groups: [],
      initialchannel: "ch1",
      initialthreads: samplelist,
      initialpage: samplepage,
      initialmode: "raw",
      initialopen: true,
    },
  }).body;
  expect(html).toContain("All (3)");
  expect(html).toContain("Risk &amp; Blocked (2)");
  expect(html).toContain("Quarantined / Muted (1)");
  expect(html).toContain("Blocked (1)");
  expect(html).toContain("Edited");
  expect(html).toContain("2 stages");
  expect(html).toContain("Team Sync");
  expect(html).toContain("reviewing");
  expect(html).toContain("Peer Alice");
  expect(html).toContain("checking");
  expect(html).toContain("Blocked by outbound guard");
  expect(html).toContain("cage_block");
  expect(html).toContain("guard:l4");
  expect(html).toContain("Dispatch -> Target Group");
  expect(html).toContain("Load older");
  expect(html).toContain("Load more");
  expect(html).toContain("Previous");
  expect(html).toContain('"nested"');
  expect(html).toContain("unparseable or missing");
});

it("renders inspector context first with human summary and collapsed technical details", () => {
  const overview = demooverview("24h");
  const baseprops = {
    channel: overview.channels[0],
    activechat: "oc_risk",
    peerprofile: {
      name: "Peer One",
      handle: "peer-one",
      role: "Reviewer",
      domains: ["platform"],
      collaboration_scope: "Read-only reviews",
    },
    focuseditem: {
      id: "out_delegated",
      kind: "outbound" as const,
      actor_kind: "user" as const,
      delegated_by: "operator-a",
      status: "applied",
      created_at: "2026-12-23T03:05:00Z",
      dispatch_group_id: "grp_99",
      dispatch_group_title: "Specialist Group",
      raw_outbound_json: '{"ok":true}',
    },
    sealedsecrets: [
      {
        key: "API_TOKEN",
        sha256_prefix: "deadbeef",
        expires_at: "2026-12-23T08:00:00Z",
        burned: false,
      },
    ],
    envelope: [{ label: "ID", value: "out_delegated" }],
    focusedraw: { text: '{\n  "ok": true\n}', parsed: true, truncated: false },
  };
  const collapsed = render(Inspector, { props: baseprops }).body;
  expect(collapsed).toContain("Peer One");
  expect(collapsed).toContain("@peer-one");
  expect(collapsed).toContain("User-Delegated Reply");
  expect(collapsed).toContain("Delegated by operator-a");
  expect(collapsed).toContain("Delivered");
  expect(collapsed).toContain("API_TOKEN");
  expect(collapsed).toContain("Open Specialist Group ↗");
  expect(collapsed).toContain("Technical details (Raw JSON)");
  expect(collapsed).toContain('aria-expanded="false"');
  expect(collapsed).not.toContain('"ok": true');

  const profilepos = collapsed.indexOf("Peer One");
  const summarypos = collapsed.indexOf("User-Delegated Reply");
  const mutepos = collapsed.indexOf("Mute this chat");
  const stoppos = collapsed.indexOf("Emergency stop bot");
  const debugpos = collapsed.indexOf("Technical details (Raw JSON)");
  expect(profilepos).toBeGreaterThan(-1);
  expect(profilepos).toBeLessThan(summarypos);
  expect(summarypos).toBeLessThan(mutepos);
  expect(mutepos).toBeLessThan(stoppos);
  expect(stoppos).toBeLessThan(debugpos);

  const expanded = render(Inspector, { props: { ...baseprops, debugopen: true, muted: true, paused: true } }).body;
  expect(expanded).toContain("Muted — incoming messages in this chat are ignored.");
  expect(expanded).toContain("Unmute chat");
  expect(expanded).toContain("All outgoing replies from this bot are paused.");
  expect(expanded).toContain("Resume replies");
  expect(expanded).toContain('aria-expanded="true"');
  expect(expanded).toContain("out_delegated");
  expect(expanded).toContain('"ok": true');
  expect(expanded).toContain("Copy");
});

it("handles backend wire shape using at, message_count, status and detail_json", () => {
  const threads: Channelthreadspage = {
    channel_id: "ch1",
    next_cursor: null,
    has_more: false,
    threads: [
      {
        chat_id: "oc_wire",
        anchor_key: "p2p:oc_wire",
        last_at: "2026-12-23T05:00:00Z",
        message_count: 3,
        risk_count: 1,
        security_event_count: 1,
        max_risk_severity: "critical",
        last_preview: "wire preview",
      },
    ],
  };
  const page: Channelthreadpage = {
    channel_id: "ch1",
    chat_id: "oc_wire",
    next_cursor: null,
    has_more: false,
    security_events: [
      {
        id: "sec_w1",
        channel_id: "ch1",
        chat_id: "oc_wire",
        severity: "critical",
        kind: "iron_cage_block",
        code: "credential_leak",
        summary: "outbound delivery blocked by gate",
        detail_json: '{"code":"credential_leak"}',
        created_at: "2026-12-23T05:01:00Z",
      },
    ],
    items: [
      {
        id: "in_w1",
        kind: "inbound",
        at: "2026-12-23T05:00:00Z",
        chat_id: "oc_wire",
        msg_type: "post",
        rendered_text: "flattened post text",
        status: "quarantined",
        risk_flags: ["red:oversight_suppression"],
      },
      {
        id: "out_w1",
        kind: "outbound",
        source: "delivery",
        at: "2026-12-23T05:02:00Z",
        chat_id: "oc_wire",
        rendered_text: "reply text",
        status: "applied",
      },
    ],
  };
  const folded = foldtimeline(page.items, page.security_events);
  expect(folded).toHaveLength(3);
  expect(folded.map((entry) => entry.item.id)).toEqual(["in_w1", "sec_w1", "out_w1"]);
  expect(folded[1].item.event_kind).toBe("iron_cage_block");
  expect(folded[1].item.raw_payload_json).toBe('{"code":"credential_leak"}');
  const html = render(Mirror, {
    props: {
      initialchannel: "ch1",
      initialthreads: threads,
      initialpage: page,
      initialopen: true,
    },
  }).body;
  expect(html).toContain("3 msgs");
  expect(html).toContain("wire preview");
  expect(html).toContain("flattened post text");
  expect(html).toContain("quarantined");
  expect(html).toContain("iron_cage_block");
});
