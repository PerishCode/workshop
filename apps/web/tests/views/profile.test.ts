import { render } from "svelte/server";
import { expect, it } from "vitest";
import type {
  Channelthread,
  Channelthreadpage,
  Channelthreadspage,
  Personprofile,
  Sealedsecret,
} from "@workshop/client";
import Mirror from "@/channels/Mirror.svelte";
import { profilepill, profiletitle, secretexpiry, secretlabel, secrettitle, secrettone } from "@/channels/pane/status";

const at = "2026-12-23T08:00:00Z";

const alice: Personprofile = {
  handle: "alice",
  name: "Alice",
  pronoun: "she/her",
  role: "platform",
  domains: ["infra", "security"],
  collaboration_scope: "on-call review",
};

const bob: Personprofile = {
  handle: "bob",
  name: "Bob",
  pronoun: "they/them",
  role: "reviewer",
  domains: ["release"],
  collaboration_scope: "change approval",
};

const active: Sealedsecret = {
  key: "api_token",
  sha256_prefix: "8f3a9c12",
  expires_at: "2026-12-23T14:30:00Z",
  burned: false,
};

const burned: Sealedsecret = {
  key: "deploy_key",
  sha256_prefix: "1b2c3d4e",
  expires_at: "2026-12-23T09:15:00Z",
  burned: true,
};

it("formats collaborator profile pills, tooltips and sealed secret capsules", () => {
  expect(profilepill(alice)).toBe("platform · she/her");
  expect(profilepill({ handle: "alice", name: "Alice", role: "platform" })).toBe("platform");
  expect(profilepill({ handle: "alice", name: "Alice", pronoun: "she/her" })).toBe("she/her");
  expect(profilepill({ handle: "alice", name: "Alice" })).toBeNull();
  expect(profilepill(null)).toBeNull();

  expect(profiletitle(alice)).toBe("@alice · domains: infra, security · scope: on-call review");
  expect(profiletitle(null)).toBeNull();

  expect(secretexpiry("2026-12-23T14:30:00Z")).toBe("14:30");
  expect(secretlabel(active)).toBe("SEALED ONE-TIME SECRET · api_token · sha256:8f3a9c12… · expires 14:30");
  expect(secretlabel(burned)).toBe("SEALED ONE-TIME SECRET · deploy_key · sha256:1b2c3d4e… · burned");
  expect(secrettone(active)).toBe("warn");
  expect(secrettone(burned)).toBe("neutral");
  expect(secrettitle(active)).toContain("active until 2026-12-23T14:30:00Z");
  expect(secrettitle(burned)).toContain("burned");
});

it("renders peer and sender profiles plus active and burned capsules in rendered and raw views", () => {
  const threads: Channelthread[] = [
    {
      chat_id: "chat-alpha",
      chat_name: "Alpha Room",
      last_at: "2026-12-23T08:05:00Z",
      message_count: 2,
      peer_profile: alice,
    },
  ];
  const list: Channelthreadspage = {
    channel_id: "ch-syn",
    next_cursor: null,
    has_more: false,
    threads,
  };
  const page: Channelthreadpage = {
    channel_id: "ch-syn",
    chat_id: "chat-alpha",
    next_cursor: null,
    has_more: false,
    security_events: [],
    items: [
      {
        id: "in-secret",
        kind: "inbound",
        at,
        chat_id: "chat-alpha",
        sender_name: "Bob",
        sender_profile: bob,
        sealed_secrets: [active, burned],
        rendered_text: "Sealed secret submitted",
        raw_payload_json: JSON.stringify({ event: "sealed_submit", count: 2 }),
      },
    ],
  };

  for (const mode of ["rendered", "raw"] as const) {
    const html = render(Mirror, {
      props: {
        initialchannel: "ch-syn",
        initialthreads: list,
        initialpage: page,
        initialmode: mode,
        initialopen: true,
      },
    }).body;

    expect(html).toContain("platform · she/her");
    expect(html).toContain("reviewer · they/them");
    expect(html).toContain("@alice · domains: infra, security · scope: on-call review");
    expect(html).toContain("@bob · domains: release · scope: change approval");
    expect(html).toContain("Peer Profile");
    expect(html).toContain("Sender Profile");
    expect(html).toContain("SEALED ONE-TIME SECRET · api_token · sha256:8f3a9c12… · expires 14:30");
    expect(html).toContain("SEALED ONE-TIME SECRET · deploy_key · sha256:1b2c3d4e… · burned");
    expect(html).toContain('data-paint="warn"');
    expect(html).toContain('data-paint="neutral"');
  }
});

it("adds zero profile or capsule UI when optional fields are absent", () => {
  const list: Channelthreadspage = {
    channel_id: "ch-syn",
    next_cursor: null,
    has_more: false,
    threads: [
      {
        chat_id: "chat-beta",
        chat_name: "Beta Room",
        last_at: at,
        message_count: 1,
      },
    ],
  };
  const page: Channelthreadpage = {
    channel_id: "ch-syn",
    chat_id: "chat-beta",
    next_cursor: null,
    has_more: false,
    security_events: [],
    items: [
      {
        id: "in-plain",
        kind: "inbound",
        at,
        chat_id: "chat-beta",
        sender_name: "Alice",
        rendered_text: "Plain message",
      },
    ],
  };
  const html = render(Mirror, {
    props: {
      initialchannel: "ch-syn",
      initialthreads: list,
      initialpage: page,
      initialopen: true,
    },
  }).body;

  expect(html).not.toContain("Peer Profile");
  expect(html).not.toContain("Sender Profile");
  expect(html).not.toContain("SEALED ONE-TIME SECRET");
});
