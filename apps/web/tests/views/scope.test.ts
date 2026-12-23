import { render } from "svelte/server";
import { expect, it, vi } from "vitest";
import { scope } from "@/chat/context";
import { Store, view } from "@/lib/store";
import Agentchat from "@/views/Agentchat.svelte";

const id = "11111111-2222-3333-4444-555555555555";
const statedir = `/Users/dev/.local/state/workshop/groups/${id}`;

function build(overrides: { "repo_root"?: string | null; "worktree_path"?: string | null; cwd?: string | null }) {
  const store = new Store();
  const data = store.data;
  const detail = view(data, data.groups[0]);
  const base = detail.agents[0];
  const agent = {
    ...base,
    "repo_root": overrides.repo_root ?? null,
    "worktree_path": overrides.worktree_path ?? null,
    cwd: overrides.cwd ?? "",
  };
  return { store, data, detail: { ...detail, agents: [agent] }, agent };
}

function composer(html: string): string {
  const start = html.indexOf('class="box ');
  expect(start).toBeGreaterThan(-1);
  return html.slice(start);
}

it("omits scope pill for unbound leaders and unbound secretaries", () => {
  const unbound = build({});
  expect(scope(unbound.agent)).toBe("");
  const html = render(Agentchat, {
    props: {
      store: unbound.store,
      detail: unbound.detail,
      data: unbound.data,
      agent: unbound.agent,
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(html).not.toContain("Global Secretary");
  expect(html).not.toContain('class="scope');
  expect(composer(html)).not.toContain('class="top');

  const secdata = { ...unbound.data, secretary: { group_id: unbound.detail.group.id, alert_on_decide: true } };
  const sechtml = render(Agentchat, {
    props: {
      store: unbound.store,
      detail: unbound.detail,
      data: secdata,
      agent: unbound.agent,
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(sechtml).not.toContain("Global Secretary");
  expect(sechtml).not.toContain('class="scope');
  expect(composer(sechtml)).not.toContain('class="top');
});

it("skips internal workshop state dirs and raw uuid basenames", () => {
  expect(scope({ "repo_root": null, "worktree_path": null, cwd: statedir })).toBe("");
  expect(scope({ "repo_root": null, "worktree_path": null, cwd: `/state/workshop/groups/${id}` })).toBe("");
  expect(
    scope({ "repo_root": null, "worktree_path": null, cwd: `C:\\Users\\dev\\.local\\state\\workshop\\groups\\${id}` }),
  ).toBe("");
  expect(scope({ "repo_root": null, "worktree_path": null, cwd: `${statedir}/scratch` })).toBe("");
  expect(scope({ "repo_root": null, "worktree_path": null, cwd: `/Users/dev/tmp/${id.toUpperCase()}` })).toBe("");
  expect(scope({ "repo_root": null, "worktree_path": `${statedir}/scratch`, cwd: "/projects/atlas" })).toBe("atlas");
  expect(scope({ "repo_root": "/projects/atlas", cwd: statedir })).toBe("atlas");

  const leaked = build({ cwd: statedir });
  const leakedhtml = render(Agentchat, {
    props: {
      store: leaked.store,
      detail: leaked.detail,
      data: leaked.data,
      agent: leaked.agent,
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(leakedhtml).not.toContain("Global Secretary");
  expect(leakedhtml).not.toContain(id);
  expect(leakedhtml).not.toContain('class="scope');
  expect(composer(leakedhtml)).not.toContain('class="top');
});

it("renders the scope pill when a concrete repo or worktree basename exists", () => {
  const bound = build({ "repo_root": "/projects/atlas/", "worktree_path": "/wt/cache" });
  expect(scope(bound.agent)).toBe("atlas");
  const html = render(Agentchat, {
    props: {
      store: bound.store,
      detail: bound.detail,
      data: bound.data,
      agent: bound.agent,
      inspect: vi.fn(),
      back: vi.fn(),
    },
  }).body;
  expect(html).toContain('class="scope');
  expect(html).toContain(">atlas</span>");
});
