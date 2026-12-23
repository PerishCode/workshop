import { afterEach, expect, it, vi } from "vitest";
import { WorkshopClient, empty, applyEvent } from "@/index";

afterEach(() => vi.unstubAllGlobals());

function stub(body: unknown) {
  const fetcher = vi.fn().mockImplementation(async () => Response.json(body));
  vi.stubGlobal("fetch", fetcher);
  return fetcher;
}

it("encodes interaction list filters", async () => {
  const fetcher = stub({ interactions: [{ id: "i1" }] });
  const api = new WorkshopClient();
  expect(await api.listInteractions({ status: "pending", target: "operator", group_id: "a b", limit: 50 })).toEqual([
    { id: "i1" },
  ]);
  await api.listInteractions();
  expect(fetcher.mock.calls[0][0]).toBe("/api/v1/interactions?status=pending&target=operator&group_id=a%20b&limit=50");
  expect(fetcher.mock.calls[1][0]).toBe("/api/v1/interactions");
});

it("reads, resolves, escalates and cancels interactions", async () => {
  const fetcher = stub({ interaction: { id: "i1" } });
  const api = new WorkshopClient();
  await api.getInteraction("i1");
  await api.resolveInteraction("i1", { ok: true }, "go");
  await api.escalateInteraction("i1", "help", { ok: false });
  await api.cancelInteraction("i1");
  const calls = fetcher.mock.calls;
  expect(calls[0][0]).toBe("/api/v1/interactions/i1");
  expect(calls[1][0]).toBe("/api/v1/interactions/i1/resolve");
  expect(calls[1][1].method).toBe("POST");
  expect(JSON.parse(calls[1][1].body)).toEqual({ payload: { ok: true }, note: "go" });
  expect(calls[2][0]).toBe("/api/v1/interactions/i1/escalate");
  expect(JSON.parse(calls[2][1].body)).toEqual({ note: "help", default_patch: { ok: false } });
  expect(calls[3][0]).toBe("/api/v1/interactions/i1/cancel");
  expect(JSON.parse(calls[3][1].body)).toEqual({});
});

it("upserts interactions from the event stream", () => {
  const row = { id: "i1", status: "pending" } as never;
  const first = applyEvent(empty(), {
    seq: 1,
    group_id: null,
    at: "t",
    payload: { type: "interaction_changed", data: row },
  });
  const next = applyEvent(first, {
    seq: 2,
    group_id: null,
    at: "t",
    payload: { type: "interaction_changed", data: { id: "i1", status: "resolved" } as never },
  });
  expect(next.interactions).toHaveLength(1);
  expect(next.interactions[0].status).toBe("resolved");
});

it("defers interactions and fetches cross-group materials", async () => {
  const mat = { id: "m1", group_id: "g1", name: "plan.md", version: 1, kind: "brief", content: "hello" };
  const body1 = {
    interaction: { id: "i1", status: "deferred_to_session" },
    jump_target: { group_id: "g1", agent_id: "a1" },
  };
  const body2 = {
    interaction: { id: "i2", status: "deferred_to_session" },
    jump_target: { group_id: "g2", agent_id: "a2" },
  };
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json(body1))
    .mockResolvedValueOnce(Response.json(body2))
    .mockResolvedValueOnce(Response.json({ material: { ...mat, author_agent_id: null, created_at: "t" } }));
  vi.stubGlobal("fetch", fetcher);
  const api = new WorkshopClient();
  const first = await api.deferInteraction("i1", "review together");
  expect(first.interaction.status).toBe("deferred_to_session");
  expect(first.jump_target).toEqual({ group_id: "g1", agent_id: "a1" });
  expect(fetcher.mock.calls[0][0]).toBe("/api/v1/interactions/i1/defer");
  expect(fetcher.mock.calls[0][1].method).toBe("POST");
  expect(JSON.parse(fetcher.mock.calls[0][1].body)).toEqual({ note: "review together" });

  await api.deferInteraction("i2");
  expect(JSON.parse(fetcher.mock.calls[1][1].body)).toEqual({});

  const doc = await api.getMaterial("m1", "i 1");
  expect(doc.name).toBe("plan.md");
  expect(fetcher.mock.calls[2][0]).toBe("/api/v1/materials/m1?interaction_id=i%201");
});

it("accepts deferred_to_session status from the event stream", () => {
  const next = applyEvent(empty(), {
    seq: 1,
    group_id: null,
    at: "t",
    payload: { type: "interaction_changed", data: { id: "i1", status: "deferred_to_session" } as never },
  });
  expect(next.interactions[0].status).toBe("deferred_to_session");
});
