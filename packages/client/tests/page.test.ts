import { afterEach, expect, it, vi } from "vitest";
import {
  WorkshopClient,
  applyEvent,
  empty,
  emptywindow,
  mergeposts,
  mergeturns,
  type Post,
  type Snapshot,
  type Turn,
} from "@/index";

afterEach(() => {
  vi.unstubAllGlobals();
});

const base = "https://workshop.perish";
const at = "2026-12-18T04:00:00Z";

function maketurn(id: string, output: string, started = at): Turn {
  return {
    id,
    group_id: "g1",
    agent_id: "a1",
    lease_id: "l1",
    template_id: null,
    harness: "codex",
    model: "gpt",
    state: "completed",
    prompt: "p",
    output,
    tools: [],
    usage: { input: 1, output: 1, cached: 0, total: 2 },
    started_at: started,
    ended_at: started,
    error: null,
  };
}

function makepost(id: string, seq: number): Post {
  return {
    id,
    seq,
    group_id: "g1",
    author_agent_id: null,
    author_label: "Operator",
    body: "post-" + seq,
    mentions: [],
    woke_agent_ids: [],
    material_ids: [],
    created_at: at,
  };
}

it("serializes group slimming and bidirectional turn/post page endpoints", async () => {
  const fetcher = vi.fn(async () => Response.json({ ok: true }));
  vi.stubGlobal("fetch", fetcher);
  const client = new WorkshopClient(base);
  await client.getGroup("g1", { turnsLimit: 0, postsLimit: 0 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1?turns_limit=0&posts_limit=0",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getTurns("g1", { agent_id: "a1", before: 50, limit: 30 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/turns?agent_id=a1&before=50&limit=30",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getTurns("g1", { agentId: "a1", after: 10, limit: 20 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/turns?agent_id=a1&after=10&limit=20",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getTurn("g1", "t1");
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/turns/t1",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getPosts("g1", { before: 40, limit: 50 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/posts?before=40&limit=50",
    expect.objectContaining({ method: "GET" }),
  );
  await client.getPosts("g1", { after: 40, limit: 25 });
  expect(fetcher).toHaveBeenLastCalledWith(
    base + "/api/v1/groups/g1/posts?after=40&limit=25",
    expect.objectContaining({ method: "GET" }),
  );
});

it("merges turn and post pages without duplicates or clobbering richer turn data", () => {
  const rich = {
    ...maketurn("t2", "long streaming output", "2026-12-18T04:01:00Z"),
    tools: [{ tool: "read", detail: "a.rs" }],
  };
  const older = maketurn("t1", "older", "2026-12-18T04:00:00Z");
  const slim = maketurn("t2", "short", "2026-12-18T04:01:00Z");
  const newer = maketurn("t3", "newer", "2026-12-18T04:02:00Z");
  const prepended = mergeturns([rich], [older, slim], true);
  expect(prepended.map((row) => row.id)).toEqual(["t1", "t2"]);
  expect(prepended[1].output).toBe("long streaming output");
  expect(prepended[1].tools).toHaveLength(1);
  const appended = mergeturns(prepended, [newer, slim], false);
  expect(appended.map((row) => row.id)).toEqual(["t1", "t2", "t3"]);

  const posts = mergeposts([makepost("p2", 2)], [makepost("p1", 1), makepost("p2", 2), makepost("p3", 3)]);
  expect(posts.map((row) => row.seq)).toEqual([1, 2, 3]);

  let snap: Snapshot = {
    ...empty(),
    postwindows: {
      g1: { ...emptywindow(), oldest: 1, newest: 2, loaded: true },
    },
  };
  snap = applyEvent(snap, { seq: 1, group_id: "g1", at, payload: { type: "post_created", data: makepost("p3", 3) } });
  expect(snap.postwindows.g1.newest).toBe(3);
  expect(snap.postwindows.g1.hasnewer).toBe(false);
  snap = applyEvent(snap, { seq: 2, group_id: "g1", at, payload: { type: "post_created", data: makepost("p5", 5) } });
  expect(snap.postwindows.g1.hasnewer).toBe(true);
});
