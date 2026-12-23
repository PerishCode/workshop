import { render } from "svelte/server";
import { expect, it } from "vitest";
import { empty, type Agent, type Group } from "@workshop/client";
import { bucket, grace, partition, resident } from "@/chat/archive";
import Rail from "@/lib/components/Rail.svelte";

const now = Date.now();
const old = new Date(now - grace - 60_000).toISOString();
const group: Group = {
  id: "g1",
  title: "Core Group",
  goal: null,
  leader_agent_id: "lead",
  status: "active",
  created_at: old,
  updated_at: old,
};

function agent(overrides: Partial<Agent> & { id: string; name: string }): Agent {
  return {
    group_id: "g1",
    template_id: null,
    tags: [],
    harness: "codex",
    tier: "standard",
    model: "gpt-test",
    effort: "medium",
    context: null,
    cwd: null,
    repo_root: null,
    base_branch: null,
    worktree_path: null,
    branch: null,
    active_lease: "lease-" + overrides.id,
    turn_state: "completed",
    created_at: old,
    ...overrides,
  };
}

it("keeps resident and active workers visible while hiding quiet and retired leaves", () => {
  const lead = agent({ id: "lead", name: "Leader", tags: ["system:leader"] });
  const active = agent({ id: "active", name: "Active", turn_state: "streaming" });
  const quiet = agent({ id: "quiet", name: "Quiet" });
  const retired = agent({ id: "retired", name: "Retired", retired_at: old });
  expect(resident(lead, group.leader_agent_id)).toBe(true);
  expect(bucket(active, group.leader_agent_id, [], [], now)).toBe("visible");
  expect(bucket(quiet, group.leader_agent_id, [], [], now)).toBe("finished");
  expect(bucket(retired, group.leader_agent_id, [], [], now)).toBe("retired");
  const split = partition([lead, active, quiet, retired], group.leader_agent_id, [], [], undefined, now);
  expect(split.visible.map((row) => row.id)).toEqual(["lead", "active"]);
  expect(split.hidden.map((row) => row.id)).toEqual(["quiet"]);
  expect(split.retired.map((row) => row.id)).toEqual(["retired"]);
});

it("adds one focused historical worker temporarily and removes it on Leader refocus", () => {
  const lead = agent({ id: "lead", name: "Leader", tags: ["system:leader"] });
  const quiet = agent({ id: "quiet", name: "Quiet" });
  const roster = [lead, quiet];
  const focused = partition(roster, group.leader_agent_id, [], [], "quiet", now);
  expect(focused.entries.map((row) => row.id)).toEqual(["lead", "quiet"]);
  expect(focused.temp?.id).toBe("quiet");
  const refocused = partition(roster, group.leader_agent_id, [], [], "lead", now);
  expect(refocused.entries.map((row) => row.id)).toEqual(["lead"]);
  expect(refocused.temp).toBeUndefined();
});

it("does not render Archive nodes or retired and quiet workers in the rail", () => {
  const data = {
    ...empty(),
    groups: [group],
    agents: [
      agent({ id: "lead", name: "Leader", tags: ["system:leader"] }),
      agent({ id: "quiet", name: "Quiet" }),
      agent({ id: "retired", name: "Retired", retired_at: old }),
    ],
  };
  const html = render(Rail, {
    props: { data, surface: "group", active: group.id, create: () => {}, select: () => {}, inspect: () => {} },
  }).body;
  expect(html).toContain("Leader");
  expect(html).not.toContain("Quiet");
  expect(html).not.toContain("Retired");
  expect(html).not.toContain("Archive");
  expect(html).not.toContain("archive:");
  expect(html).not.toContain("archived");
});
