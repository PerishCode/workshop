import { afterEach, expect, it, vi } from "vitest";
import {
  WorkshopClient,
  applyEvent,
  empty,
  type Dashtab,
  type Grouptab,
  type Payload,
  type Preferences,
  type Theme,
} from "@/index";

afterEach(() => vi.unstubAllGlobals());
const base = "https://workshop.perish";
const client = new WorkshopClient(base + "/");
const at = "2026-12-21T08:00:00Z";

it("serializes getPreferences and updatePreferences routes", async () => {
  const initial: Preferences = { theme: "dark" };
  const updated: Preferences = { theme: "light" };
  const system: Preferences = { theme: "system" };
  vi.stubGlobal(
    "fetch",
    vi
      .fn()
      .mockResolvedValueOnce(Response.json({ preferences: initial }))
      .mockResolvedValueOnce(Response.json({ preferences: updated }))
      .mockResolvedValueOnce(Response.json({ preferences: system })),
  );
  await expect(client.getPreferences()).resolves.toEqual({ preferences: initial });
  await expect(client.updatePreferences({ theme: "light" })).resolves.toEqual({ preferences: updated });
  await expect(client.updatePreferences({ theme: "system" })).resolves.toEqual({ preferences: system });
  const calls = vi.mocked(fetch).mock.calls;
  expect(calls.map(([url]) => url)).toEqual([
    base + "/api/v1/preferences",
    base + "/api/v1/preferences",
    base + "/api/v1/preferences",
  ]);
  expect(calls[0][1]?.method).toBe("GET");
  expect(calls[1][1]?.method).toBe("PATCH");
  expect(JSON.parse(String(calls[1][1]?.body))).toEqual({ theme: "light" });
  expect(calls[2][1]?.method).toBe("PATCH");
  expect(JSON.parse(String(calls[2][1]?.body))).toEqual({ theme: "system" });
});

it("applies preferences_changed events immutably and ignores stale sequences", () => {
  const modes: Theme[] = ["dark", "light", "system"];
  let data = empty();
  expect(data.preferences).toBeUndefined();
  for (const theme of modes) {
    const payload: Payload = { type: "preferences_changed", data: { theme } };
    const before = structuredClone(data);
    const event = { seq: data.seq + 1, group_id: null, at, payload };
    const next = applyEvent(data, event);
    expect(data).toEqual(before);
    expect(next.preferences).toEqual({ theme });
    expect(applyEvent(next, event)).toBe(next);
    data = next;
  }
});

it("serializes dashboard_tab and group_dashboard_tab preferences", async () => {
  const tabs: Dashtab[] = ["overview", "telemetry", "operations", "governance"];
  const grouptab: Grouptab = "governance";
  const fetcher = vi.fn();
  for (const tab of tabs) {
    fetcher.mockResolvedValueOnce(
      Response.json({ preferences: { theme: "dark", dashboard_tab: tab, group_dashboard_tab: grouptab } }),
    );
  }
  vi.stubGlobal("fetch", fetcher);
  let state = empty();
  for (const [index, tab] of tabs.entries()) {
    const saved: Preferences = { theme: "dark", dashboard_tab: tab, group_dashboard_tab: grouptab };
    await expect(client.updatePreferences({ dashboard_tab: tab, group_dashboard_tab: grouptab })).resolves.toEqual({
      preferences: saved,
    });
    expect(JSON.parse(String(fetcher.mock.calls[index][1]?.body))).toEqual({
      dashboard_tab: tab,
      group_dashboard_tab: "governance",
    });
    state = applyEvent(state, {
      seq: index + 1,
      group_id: null,
      at,
      payload: { type: "preferences_changed", data: saved },
    });
    expect(state.preferences).toEqual(saved);
  }
});

it("serializes renameAgent and openLocal routes", async () => {
  const fetcher = vi
    .fn()
    .mockResolvedValueOnce(Response.json({ agent: { id: "a1", name: "nova" } }))
    .mockResolvedValueOnce(Response.json({ path: "/tmp/demo.md" }));
  vi.stubGlobal("fetch", fetcher);
  await expect(client.renameAgent("g1", "a1", "nova")).resolves.toEqual({ agent: { id: "a1", name: "nova" } });
  await expect(client.openLocal({ path: "/tmp/demo.md", line: 12, reveal: true })).resolves.toEqual({
    path: "/tmp/demo.md",
  });
  expect(fetcher.mock.calls.map(([url]) => url)).toEqual([
    base + "/api/v1/groups/g1/agents/a1",
    base + "/api/v1/local/open",
  ]);
  expect(fetcher.mock.calls[0][1]?.method).toBe("PATCH");
  expect(JSON.parse(String(fetcher.mock.calls[0][1]?.body))).toEqual({ name: "nova" });
  expect(fetcher.mock.calls[1][1]?.method).toBe("POST");
  expect(JSON.parse(String(fetcher.mock.calls[1][1]?.body))).toEqual({
    path: "/tmp/demo.md",
    line: 12,
    reveal: true,
  });
});
