import { render } from "svelte/server";
import { expect, it } from "vitest";
import type { Channelthread, Channelthreadpage, Channelthreadspage } from "@workshop/client";
import Mirror from "@/channels/Mirror.svelte";
import { filtercounts, filterthreads, rawenvelope } from "@/channels/mirror";
import { actorkind, delegatedby, isuserthread, nondelegablecode } from "@/channels/pane/status";

const at = "2026-12-23T06:00:00Z";

const threads: Channelthread[] = [
  {
    chat_id: "chat-user-flag",
    chat_name: "Flagged Room",
    last_at: "2026-12-23T06:03:00Z",
    message_count: 2,
    has_user_actor: true,
  },
  {
    chat_id: "chat-user-count",
    chat_name: "Counted Room",
    last_at: "2026-12-23T06:02:00Z",
    message_count: 3,
    user_actor_count: 2,
  },
  {
    chat_id: "chat-bot-only",
    chat_name: "Standard Room",
    last_at: "2026-12-23T06:01:00Z",
    message_count: 2,
    has_user_actor: false,
    user_actor_count: 0,
  },
];

it("classifies outbound actor kind with bot fallback and filters user threads", () => {
  expect(actorkind({ actor_kind: "user" })).toBe("user");
  expect(actorkind({ actor_kind: "bot" })).toBe("bot");
  expect(actorkind({ actor_kind: null })).toBe("bot");
  expect(actorkind({})).toBe("bot");
  expect(delegatedby({ delegated_by: "  principal-alpha  " })).toBe("principal-alpha");
  expect(delegatedby({ delegated_by: "   " })).toBeNull();
  expect(delegatedby({})).toBeNull();

  expect(isuserthread(threads[0])).toBe(true);
  expect(isuserthread(threads[1])).toBe(true);
  expect(isuserthread(threads[2])).toBe(false);
  expect(isuserthread(threads[2], new Set(["chat-bot-only"]))).toBe(true);

  expect(filterthreads(threads, "user").map((row) => row.chat_id)).toEqual(["chat-user-flag", "chat-user-count"]);
  expect(filtercounts(threads).user).toBe(2);
  expect(filterthreads(threads, "user", new Set(["chat-bot-only"])).map((row) => row.chat_id)).toEqual([
    "chat-user-flag",
    "chat-user-count",
    "chat-bot-only",
  ]);
  expect(filtercounts(threads, new Set(["chat-bot-only"])).user).toBe(3);

  const env = rawenvelope({
    id: "out-user-1",
    kind: "outbound",
    actor_kind: "user",
    delegated_by: "principal-alpha",
    created_at: at,
  });
  expect(env.some((row) => row.label === "Actor Kind" && row.value === "user")).toBe(true);
  expect(env.some((row) => row.label === "Delegated By" && row.value === "principal-alpha")).toBe(true);

  const botenv = rawenvelope({ id: "out-bot-1", kind: "outbound", created_at: at });
  expect(botenv.some((row) => row.label === "Actor Kind" && row.value === "bot")).toBe(true);
});

it("renders user actor badge, bot fallback badge, user filter pill and non-delegable security card", () => {
  const list: Channelthreadspage = {
    channel_id: "ch-syn",
    next_cursor: null,
    has_more: false,
    threads,
  };
  const page: Channelthreadpage = {
    channel_id: "ch-syn",
    chat_id: "chat-bot-only",
    next_cursor: null,
    has_more: false,
    security_events: [
      {
        id: "sec-non-delegable",
        channel_id: "ch-syn",
        chat_id: "chat-bot-only",
        severity: "critical",
        event_kind: "policy_block",
        code: nondelegablecode,
        summary: "Write action cannot be delegated as user actor.",
        detail_json: '{"rule":"delegation_write_guard","code":"user_identity_write_non_delegable"}',
        created_at: at,
      },
    ],
    items: [
      {
        id: "out-delegated",
        kind: "outbound",
        source: "delivery",
        actor_kind: "user",
        delegated_by: "principal-alpha",
        at,
        chat_id: "chat-bot-only",
        rendered_text: "Sent on behalf of principal",
      },
      {
        id: "out-fallback",
        kind: "outbound",
        source: "delivery",
        at,
        chat_id: "chat-bot-only",
        rendered_text: "Sent as default bot",
      },
      {
        id: "out-explicit-bot",
        kind: "outbound",
        source: "delivery",
        actor_kind: "bot",
        at,
        chat_id: "chat-bot-only",
        rendered_text: "Sent as explicit bot",
      },
    ],
  };
  const html = render(Mirror, {
    props: {
      initialchannel: "ch-syn",
      initialthreads: list,
      initialpage: page,
      initialpanel: "group",
      initialopen: true,
    },
  }).body;

  expect(html).toContain("群聊");
  expect(html).toContain("Actor: User (Principal Delegated)");
  expect(html).toContain("Delegated by principal-alpha");
  expect(html).toContain("principal-alpha");
  expect(html).toContain("Bot");
  expect(html).not.toContain("2 user");
  expect(html).toContain("user_identity_write_non_delegable");
  expect(html).toContain("rule: delegation_write_guard");
  expect(html).toContain("Write action cannot be delegated as user actor.");
  expect(html).toContain("查看安全告警 policy_block");
  expect(html).toContain("查看原始报文");
});
