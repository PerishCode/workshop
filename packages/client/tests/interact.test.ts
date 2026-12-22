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
