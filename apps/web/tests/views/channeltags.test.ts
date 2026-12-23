import { render } from "svelte/server";
import { expect, it } from "vitest";
import type { Channelthread } from "@workshop/client";
import { abnormaldisposition, highsignalflags, senderlabel, threadicon, threadmatches } from "@/channels/mirror";
import Threadfilters from "@/channels/pane/Threadfilters.svelte";
import Timeline from "@/channels/pane/Timeline.svelte";

it("resolves group and direct icons and matches query and tag filters", () => {
  const group: Channelthread = {
    channel_id: "ch1",
    chat_id: "oc_group_1",
    chat_name: "Release Room",
    tags: ["Release", "oncall"],
    peer_profile: { name: "Alex", handle: "alex", domains: ["infra"] },
  };
  const inferredgroup: Channelthread = { channel_id: "ch1", chat_id: "oc_group_2", chat_name: "Ops Sync" };
  const direct: Channelthread = { channel_id: "ch1", chat_id: "p2p:user_1", peer_name: "Sam", tags: ["design"] };
  expect(threadicon(group)).toBe("formation");
  expect(threadicon(inferredgroup)).toBe("formation");
  expect(threadicon(direct)).toBe("seat");
  expect(threadmatches(group, "#release")).toBe(true);
  expect(threadmatches(group, "infra")).toBe(true);
  expect(threadmatches(group, "", "#oncall")).toBe(true);
  expect(threadmatches(direct, "", "oncall")).toBe(false);
});

it("suppresses raw sender ids and noisy timeline tags while preserving abnormal flags", () => {
  expect(senderlabel({ sender_id: "ou_secret_raw" } as never)).toBe("Collaborator");
  expect(senderlabel({ sender_name: "Taylor", sender_id: "ou_secret_raw" } as never)).toBe("Taylor");
  expect(
    highsignalflags(["inbound", "outbound", "woke", "sent", "applied", "delivered", "text", "yellow:credential"]),
  ).toEqual(["yellow:credential"]);
  expect(abnormaldisposition({ disposition: "delivered" })).toBeNull();
  expect(abnormaldisposition({ disposition: "woke" })).toBeNull();
  expect(abnormaldisposition({ disposition: "quarantined" })).toBe("quarantined");
  expect(abnormaldisposition({ status: "failed" })).toBe("failed");
});

it("renders thread search bar, active tag chip, and clean timeline without noise tags", () => {
  const filters = render(Threadfilters, {
    props: {
      channeloptions: [{ value: "ch1", label: "Bot A" }],
      activeid: "ch1",
      query: "ops",
      tag: "release",
      filter: "all",
      counts: { all: 2, user: 0, risk: 1, muted: 0, blocked: 0 },
      onchannel: () => {},
      onfilter: () => {},
    },
  }).body;
  expect(filters).toContain("Search chats or #tags...");
  expect(filters).toContain("#release ×");

  const entry = {
    key: "in_1",
    stages: 1,
    history: [],
    item: {
      id: "in_1",
      kind: "inbound" as const,
      chat_id: "oc_1",
      sender_id: "ou_raw_hidden",
      msg_type: "text",
      disposition: "woke",
      status: "delivered",
      rendered_text: "Check status",
      risk_flags: ["inbound", "woke", "text", "yellow:policy"],
      created_at: "2026-12-23T09:00:00Z",
    },
  };
  const timeline = render(Timeline, { props: { entries: [entry] } }).body;
  expect(timeline).toContain("Collaborator");
  expect(timeline).toContain("yellow:policy");
  expect(timeline).not.toContain("ou_raw_hidden");
  expect(timeline).not.toContain(">woke<");
  expect(timeline).not.toContain(">delivered<");
  expect(timeline).not.toContain(">inbound<");
  expect(timeline).not.toContain(">text<");
});
