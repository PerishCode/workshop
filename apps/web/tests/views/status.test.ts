import { render } from "svelte/server";
import { expect, it } from "vitest";
import type { Channelthreadpage, Channelthreadspage } from "@workshop/client";
import Mirror from "@/channels/Mirror.svelte";
import { elapsed, livelabel, livestatus, securityrule } from "@/channels/pane/status";

it("resolves live_status with legacy fallback and hides closed status", () => {
  const now = Date.parse("2026-12-23T06:02:05Z");
  const open = livestatus({
    live_status: {
      closed: false,
      stage: "running",
      label: "Verifying",
      eta: "30s",
      updated_at: "2026-12-23T06:00:00Z",
    },
  });
  expect(open).toEqual({ text: "Verifying", eta: "30s", updated: "2026-12-23T06:00:00Z" });
  expect(livelabel(open!, now)).toBe("Verifying · ETA 30s · 2m");
  expect(elapsed("2026-12-23T06:01:50Z", now)).toBe("15s");
  expect(elapsed("2026-12-23T04:57:05Z", now)).toBe("1h 5m");
  expect(elapsed("2026-12-23T06:03:00Z", now)).toBe("");
  expect(
    livestatus({
      live_status: { closed: true, stage: "running", label: "Done" },
      active_live_stage: "stale_stage",
      active_live_status: { stage: "stale_status", updated_at: "2026-12-23T06:00:00Z" },
    }),
  ).toBeNull();
  expect(livestatus({ active_live_stage: "triage", last_at: "2026-12-23T06:01:05Z" })).toEqual({
    text: "triage",
    eta: null,
    updated: "2026-12-23T06:01:05Z",
  });
  expect(livestatus({ active_live_status: { stage: "checking", updated_at: "2026-12-23T06:01:00Z" } })).toEqual({
    text: "checking",
    eta: null,
    updated: "2026-12-23T06:01:00Z",
  });
});

it("parses IronCage sub-rules safely without leaking secrets", () => {
  expect(securityrule({ detail_json: '{"rule":"uri_secret"}' })).toBe("uri_secret");
  expect(securityrule({ detail: { rule: "jwt" } })).toBe("jwt");
  expect(securityrule({ raw_payload_json: '{"rule":"path_leak"}' })).toBe("path_leak");
  expect(securityrule({ detail_json: "{malformed", raw_payload_json: '{"rule":"bearer"}' })).toBe("bearer");
  expect(securityrule({ detail_json: '{"code":"no_rule"}' })).toBeNull();
  expect(securityrule({ detail_json: '{"rule":"mention_all"}' })).toBe("mention_all");
  expect(securityrule({ detail_json: '{"rule":"rate_limit"}' })).toBe("rate_limit");
  expect(securityrule({ detail_json: '{"rule":"Bearer secret_value_with_space"}' })).toBeNull();
});

it("renders live capsules, collapses closed badges, and shows clickable security rule pills", () => {
  const at = "2026-12-23T06:00:00Z";
  const threads: Channelthreadspage = {
    channel_id: "ch1",
    next_cursor: null,
    has_more: false,
    threads: [
      {
        chat_id: "c_open",
        chat_name: "Open Chat",
        last_at: at,
        live_status: { closed: false, stage: "running", label: "Verifying", eta: "30s" },
      },
      {
        chat_id: "c_done",
        chat_name: "Done Chat",
        last_at: at,
        active_live_stage: "hidden_stage",
        live_status: { closed: true, stage: "hidden_stage", label: "hidden_label" },
      },
    ],
  };
  const page: Channelthreadpage = {
    channel_id: "ch1",
    chat_id: "c_open",
    next_cursor: null,
    has_more: false,
    security_events: [
      {
        id: "sec_rule",
        channel_id: "ch1",
        chat_id: "c_open",
        severity: "red",
        kind: "cage_block",
        summary: "Blocked outbound secret",
        detail_json: '{"rule":"uri_secret"}',
        created_at: at,
      },
      {
        id: "sec_legacy",
        channel_id: "ch1",
        chat_id: "c_open",
        severity: "red",
        kind: "cage_block",
        summary: "Legacy block without rule",
        created_at: at,
      },
    ],
    items: [
      {
        id: "in_open",
        kind: "inbound",
        at,
        chat_id: "c_open",
        sender_name: "Sender One",
        rendered_text: "checking",
        live_status: { closed: false, stage: "building", eta: "20s" },
      },
      {
        id: "in_closed",
        kind: "inbound",
        at,
        chat_id: "c_open",
        sender_name: "Sender Two",
        rendered_text: "done",
        active_live_status: { stage: "stale_badge", updated_at: at },
        live_status: { closed: true, stage: "stale_badge" },
      },
    ],
  };
  const html = render(Mirror, {
    props: {
      initialchannel: "ch1",
      initialthreads: threads,
      initialpage: page,
      initialpanel: "group",
      initialopen: true,
    },
  }).body;
  expect(html).toContain("处理中");
  expect(html).toContain("building · ETA 20s");
  expect(html).not.toContain("hidden_stage");
  expect(html).not.toContain("hidden_label");
  expect(html).not.toContain("stale_badge");
  expect(html).toContain("rule: uri_secret");
  expect(html).toContain("mono");
  expect(html).toContain("查看安全告警 cage_block");
  expect(html).toContain("Legacy block without rule");
  expect(html).toContain("查看原始报文");
});
