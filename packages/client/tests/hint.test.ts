import { afterEach, expect, it, vi } from "vitest";
import {
  WorkshopClient,
  applyEvent,
  empty,
  reordergroups,
  sortgroups,
  type Group,
  type Hintconfig,
  type Payload,
} from "@/index";

afterEach(() => {
  vi.unstubAllGlobals();
});

const base = "https://workshop.perish";
const client = new WorkshopClient(base + "/");

function mockfetch(payload: unknown) {
  const spy = vi.fn().mockImplementation(async () => Response.json(payload));
  vi.stubGlobal("fetch", spy);
  return spy;
}

function makegroup(id: string, title: string, order?: number, created = "2026-04-10T00:00:00Z"): Group {
  return {
    id,
    title,
    goal: null,
    leader_agent_id: null,
    status: "active",
    sort_order: order,
    created_at: created,
    updated_at: created,
  };
}

it("lists groups with optional status filter and calls reorder and retire endpoints", async () => {
  const spy = mockfetch({ groups: [] });
  await client.listGroups();
  expect(spy.mock.calls[0]?.[0]).toBe(`${base}/api/v1/groups`);

  await client.listGroups("retired");
  expect(spy.mock.calls[1]?.[0]).toBe(`${base}/api/v1/groups?status=retired`);

  await client.reorderGroups(["g2", "g1"]);
  expect(spy.mock.calls[2]?.[0]).toBe(`${base}/api/v1/groups/reorder`);
  expect(spy.mock.calls[2]?.[1]).toMatchObject({
    method: "POST",
    body: JSON.stringify({ group_ids: ["g2", "g1"] }),
  });

  await client.retireGroup("g/1", "Done shipping");
  expect(spy.mock.calls[3]?.[0]).toBe(`${base}/api/v1/groups/g%2F1/retire`);
  expect(spy.mock.calls[3]?.[1]).toMatchObject({
    method: "POST",
    body: JSON.stringify({ reason: "Done shipping" }),
  });

  await client.retireGroup("g2");
  expect(spy.mock.calls[4]?.[1]).toMatchObject({
    method: "POST",
    body: JSON.stringify({}),
  });
});

it("calls group hint and global hint settings endpoints", async () => {
  const hint: Hintconfig = {
    enabled: true,
    interval_mins: 30,
    condition: "open_work",
    max_consecutive: 3,
    message: "Idle check",
  };
  const spy = mockfetch({ hint });
  await client.getHintConfig();
  expect(spy.mock.calls[0]?.[0]).toBe(`${base}/api/v1/settings/hint`);

  await client.updateHintConfig({ interval_mins: 45, condition: "always" });
  expect(spy.mock.calls[1]?.[0]).toBe(`${base}/api/v1/settings/hint`);
  expect(spy.mock.calls[1]?.[1]).toMatchObject({
    method: "PATCH",
    body: JSON.stringify({ interval_mins: 45, condition: "always" }),
  });

  await client.updateGroupHint("g/1", { action: "snooze", snooze_mins: 120 });
  expect(spy.mock.calls[2]?.[0]).toBe(`${base}/api/v1/groups/g%2F1/hint`);
  expect(spy.mock.calls[2]?.[1]).toMatchObject({
    method: "POST",
    body: JSON.stringify({ action: "snooze", snooze_mins: 120 }),
  });

  await client.updateGroupHint("g/1", { cadence: "1h" });
  expect(spy.mock.calls[3]?.[0]).toBe(`${base}/api/v1/groups/g%2F1/hint`);
  expect(spy.mock.calls[3]?.[1]).toMatchObject({
    method: "POST",
    body: JSON.stringify({ cadence: "1h" }),
  });
});

function envelope(seq: number, payload: Payload) {
  return { seq, group_id: null, at: "2026-04-10T00:00:00Z", payload };
}

it("reduces groups_reordered, hint_config_changed, and preserves sort_order across group_changed", () => {
  const first = makegroup("g1", "One", 1);
  const second = makegroup("g2", "Two", 0);
  const hint: Hintconfig = {
    enabled: false,
    interval_mins: 60,
    condition: "always",
    max_consecutive: 5,
    message: "Custom hint",
  };

  expect(sortgroups([first, second]).map((group) => group.id)).toEqual(["g2", "g1"]);
  expect(reordergroups([second, first], ["g1", "g2"]).map((group) => [group.id, group.sort_order])).toEqual([
    ["g1", 0],
    ["g2", 1],
  ]);

  let snap = empty();
  snap = applyEvent(snap, envelope(1, { type: "group_changed", data: first }));
  snap = applyEvent(snap, envelope(2, { type: "group_changed", data: second }));
  expect(snap.groups.map((group) => group.id)).toEqual(["g2", "g1"]);

  const groups = [
    { ...first, sort_order: 0 },
    { ...second, sort_order: 1 },
  ];
  snap = applyEvent(snap, envelope(3, { type: "groups_reordered", data: { groups } }));
  expect(snap.groups.map((group) => group.id)).toEqual(["g1", "g2"]);

  snap = applyEvent(snap, envelope(4, { type: "hint_config_changed", data: hint }));
  expect(snap.hint).toEqual(hint);
});
