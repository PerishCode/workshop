import {
  empty,
  type Action,
  type Agent,
  type Daemonstatus,
  type Dashboard,
  type Group,
  type Harnessinfo,
  type Provider,
  type Snapshot,
  type Task,
  type Taskstep,
  type Taskstatus,
  type Template,
  type Timestamp,
  type Turn,
  type Usage,
} from "@workshop/client";
import { demointeractions } from "../dock/demo";
import { demohint } from "../views/group/hints";
import { computedashboard } from "../views/group/sub/metrics";
import { democheckouts, demoitems, demoprojects } from "./project";
export { demoquota } from "../dock/demo";

export const at: Timestamp = "2026-12-17T10:30:00Z";
const dates = { created_at: at, updated_at: at };

const group: Group = {
  id: "release",
  title: "Release readiness",
  goal: "Verify cache isolation and ship release",
  leader_agent_id: "ada",
  status: "active",
  ...dates,
};

const base = { group_id: group.id, created_at: at };

const providers: Provider[] = [
  {
    id: "prv-openrouter",
    name: "OpenRouter",
    harness: "codex",
    base_url: "https://openrouter.ai/api/v1",
    wire_api: "responses",
    has_api_key: true,
    api_key_hint: "sk-…demo",
    ...dates,
  },
];

const templates: Template[] = [
  {
    id: "tpl-agy-heavy",
    name: "agy-heavy",
    harness: "antigravity",
    tier: "heavy",
    model: "gemini-4-neon-high",
    effort: "high",
    description: "Heavy Antigravity preset for group leaders, architecture, and final verdicts.",
    context: "",
    builtin: true,
    ...dates,
  },
  {
    id: "tpl-agy-standard",
    name: "agy-standard",
    harness: "antigravity",
    tier: "standard",
    model: "gemini-helium-high",
    effort: "high",
    description: "Standard Antigravity preset for complex workers, multi-module edits, and reviews.",
    context: "",
    builtin: true,
    ...dates,
  },
  {
    id: "tpl-agy-light",
    name: "agy-light",
    harness: "antigravity",
    tier: "light",
    model: "gemini-helium-medium",
    effort: "medium",
    description: "Light Antigravity preset for simple workers, exploration, tests, and routine checks.",
    context: "",
    builtin: true,
    ...dates,
  },
  {
    id: "tpl-codex-heavy",
    name: "codex-heavy",
    harness: "codex",
    tier: "heavy",
    model: "gpt-6.3-astra",
    effort: "high",
    description: "Heavy Codex preset for group leaders, architecture, and complex problem solving.",
    context: "",
    builtin: true,
    ...dates,
  },
  {
    id: "tpl-codex-standard",
    name: "codex-standard",
    harness: "codex",
    tier: "standard",
    model: "gpt-6.3-astra",
    effort: "medium",
    description: "Standard Codex preset for complex workers, feature implementation, and debugging.",
    context: "",
    builtin: true,
    ...dates,
  },
  {
    id: "tpl-codex-light",
    name: "codex-light",
    harness: "codex",
    tier: "light",
    model: "gpt-6.2-sol",
    effort: "medium",
    description: "Light Codex preset for simple workers, targeted edits, scans, and verification.",
    context: "",
    builtin: true,
    ...dates,
  },
];

const agent: Agent = {
  ...base,
  id: "ada",
  template_id: "tpl-agy-heavy",
  name: "Ada",
  tags: ["system:leader", "release"],
  harness: "antigravity",
  tier: "heavy",
  effort: "high",
  model: "gemini-4-neon-high",
  context: null,
  cwd: null,
  repo_root: "/projects/atlas",
  base_branch: "main",
  active_lease: "build",
  turn_state: "streaming",
  branch: "release/cache",
  worktree_path: "/worktrees/cache",
};

const adausage: Usage = { input: 8200, output: 2100, cached: 400, total: 10300 };
const linusage: Usage = { input: 3600, output: 900, cached: 200, total: 4500 };

const verifysteps: Taskstep[] = [
  { id: "s1", label: "Run warm cache suite", status: "done" },
  { id: "s2", label: "Run cold cache suite", status: "done" },
  { id: "s3", label: "Compare isolation results", status: "doing" },
  { id: "s4", label: "Write verification report", status: "pending" },
];

const buildsteps: Taskstep[] = [
  { id: "s1", label: "Read current cache key", status: "done" },
  { id: "s2", label: "Add platform segment", status: "doing" },
  { id: "s3", label: "Update fixtures", status: "pending" },
];

const adaturn: Turn = {
  id: "turn-build",
  group_id: group.id,
  agent_id: "ada",
  lease_id: "build",
  template_id: "tpl-agy-heavy",
  harness: "antigravity",
  model: "gemini-4-neon-high",
  state: "streaming",
  origin: "human",
  source_label: "Operator",
  source_ref: null,
  prompt: "Update the cache key to include the target platform and run the release suite against a cold cache.",
  output: "The cache key now includes the target platform.\nRunning the release suite against a cold cache…",
  tools: [
    { tool: "read", detail: "src/cache.ts" },
    { tool: "shell", detail: "pnpm test" },
  ],
  ops_summary: {
    total_ops: 14,
    edit_ops: 3,
    streaks: [
      { category: "read", ops: 4, serial_waves: 2, duration_ms: 9000 },
      { category: "edit", ops: 3, serial_waves: 2, duration_ms: 8000 },
      { category: "shell", ops: 7, serial_waves: 4, duration_ms: 19000 },
    ],
  },
  steers: [
    {
      id: "steer-build",
      origin: "human",
      source_label: "Operator",
      source_ref: null,
      text: "Also cover the Windows path separators before running the suite.",
      sent_at: "2026-12-17T10:29:36Z",
      tool_index: 1,
      output_offset: 47,
    },
  ],
  usage: adausage,
  started_at: "2026-12-17T10:29:18Z",
  ended_at: "2026-12-17T10:29:54Z",
  error: null,
};

const linturn: Turn = {
  id: "turn-review",
  group_id: group.id,
  agent_id: "lin",
  lease_id: "review",
  template_id: "tpl-codex-standard",
  harness: "codex",
  model: "gpt-6.3-astra",
  state: "completed",
  origin: "human",
  source_label: "Operator",
  source_ref: null,
  prompt: "Verify cache isolation on warm and cold runs and report back.",
  output: "Integration suite verified against a cold cache.",
  tools: [{ tool: "shell", detail: "pnpm test:cold" }],
  ops_summary: {
    total_ops: 5,
    edit_ops: 1,
    streaks: [
      { category: "verify", ops: 2, serial_waves: 1, duration_ms: 14000 },
      { category: "edit", ops: 1, serial_waves: 1, duration_ms: 5000 },
      { category: "git", ops: 1, serial_waves: 1, duration_ms: 5000 },
      { category: "orchestrate", ops: 1, serial_waves: 1, duration_ms: 4000 },
    ],
  },
  usage: linusage,
  started_at: "2026-12-17T10:29:30Z",
  ended_at: "2026-12-17T10:29:58Z",
  error: null,
};

export function fixture(): Snapshot {
  const data: Snapshot = {
    ...empty(),
    hint: demohint(),
    groups: [
      group,
      {
        ...group,
        id: "audit",
        title: "Dependency audit",
        goal: "Audit third-party licenses",
        leader_agent_id: null,
        status: "paused",
      },
    ],
    templates: templates.map((item) => ({ ...item })),
    providers: providers.map((item) => ({ ...item })),
    projects: demoprojects(),
    items: demoitems(),
    checkouts: democheckouts(),
    interactions: demointeractions(),
    agents: [
      { ...agent, tags: [...agent.tags] },
      {
        ...agent,
        id: "lin",
        template_id: "tpl-codex-standard",
        name: "Lin",
        tags: ["system:worker", "verifier"],
        harness: "codex",
        tier: "standard",
        model: "gpt-6.3-astra",
        effort: "medium",
        context: null,
        active_lease: "review",
        turn_state: "completed",
        branch: "release/review",
        worktree_path: "/worktrees/review",
      },
    ],
    leases: [
      {
        id: "build",
        agent_id: "ada",
        group_id: group.id,
        generation: 1,
        harness: "antigravity",
        model: "gemini-4-neon-high",
        token_hash: "demo-hash-build",
        thread_ref: "thread-build",
        active: true,
        started_at: at,
        ended_at: null,
      },
      {
        id: "review",
        agent_id: "lin",
        group_id: group.id,
        generation: 1,
        harness: "codex",
        model: "gpt-6.3-astra",
        token_hash: "demo-hash-review",
        thread_ref: "thread-review",
        active: true,
        started_at: at,
        ended_at: null,
      },
    ],
    history: [
      { ...adaturn, usage: { ...adausage }, tools: adaturn.tools.map((item) => ({ ...item })) },
      { ...linturn, usage: { ...linusage }, tools: linturn.tools.map((item) => ({ ...item })) },
    ],
    output: {
      build: adaturn.output,
      review: linturn.output,
    },
    tools: {
      build: adaturn.tools.map((item) => ({ ...item })),
      review: linturn.tools.map((item) => ({ ...item })),
    },
    turns: {
      build: { ...adaturn, usage: { ...adausage }, tools: adaturn.tools.map((item) => ({ ...item })) },
      review: { ...linturn, usage: { ...linusage }, tools: linturn.tools.map((item) => ({ ...item })) },
    },
    usage: {
      ada: { ...adausage },
      lin: { ...linusage },
    },
    materials: [1, 2].map((version) => ({
      ...base,
      id: "brief" + version,
      version,
      name: "Release checklist",
      kind: "brief",
      content:
        "Verify cold starts on both platforms." +
        (version === 2 ? "\nAttach the integration report before signing off." : ""),
      author_agent_id: "ada",
    })),
    posts: [
      {
        ...base,
        id: "first",
        seq: 1,
        author_label: "Ada",
        author_agent_id: "ada",
        origin: "agent",
        body: "Cache changes are ready for review.",
        mentions: ["Lin"],
        woke_agent_ids: ["lin"],
        material_ids: ["brief2"],
      },
    ],
    cursors: [
      { agent_id: "ada", last_seq: 1, updated_at: at },
      { agent_id: "lin", last_seq: 0, updated_at: at },
    ],
    tasks: [
      {
        ...base,
        id: "verify",
        kind: "verify",
        title: "Verify cache isolation",
        assignee_agent_id: "lin",
        issuer_agent_id: "ada",
        status: "submitted",
        repair_budget: 2,
        repair_count: 0,
        summary: "Compare warm and cold runs.",
        verdict: null,
        material_ids: ["brief2"],
        phase: "verifying",
        progress: 60,
        status_note: "Comparing warm and cold run timings",
        steps: verifysteps,
        updated_at: at,
      },
      {
        ...base,
        id: "build",
        kind: "implement",
        title: "Include platform in cache key",
        assignee_agent_id: "ada",
        issuer_agent_id: null,
        status: "open",
        repair_budget: 1,
        repair_count: 0,
        summary: "Thread the target platform through the cache key.",
        verdict: null,
        material_ids: [],
        phase: "working",
        progress: 35,
        status_note: "Updating src/cache.ts",
        steps: buildsteps,
        updated_at: at,
      },
    ],
  };
  data.harnesses = demoharnesses(data);
  return data;
}

export function demoharnesses(data: Snapshot): Harnessinfo[] {
  const count = (kind: Harnessinfo["kind"]) => data.agents.filter((row) => row.harness === kind && row.active_lease);
  return [
    {
      kind: "codex",
      binary: "codex",
      available: true,
      version: "0.118.0",
      default_model: "gpt-6.3-astra",
      models: ["gpt-6.3-astra", "gpt-6.2-astra", "gpt-6.2-sol"],
      active_agents: count("codex").length,
      profile_path: "~/.config/workshop/profile",
      env: [],
    },
    {
      kind: "antigravity",
      binary: "agy",
      available: true,
      version: "0.9.4",
      default_model: "gemini-4-neon-high",
      models: ["gemini-4-neon-high", "gemini-helium-high", "gemini-helium-medium", "gemini-4-carbon-high"],
      active_agents: count("antigravity").length,
      profile_path: "~/.config/workshop/profile",
      env: [{ key: "AGY_CLI_AUTO_COMPACT_OVERRIDE", value: "180K", source: "default" }],
    },
    {
      kind: "pi",
      binary: "pi",
      available: true,
      version: "0.1.0",
      default_model: "deepseek-chat",
      models: ["deepseek-chat", "deepseek-reasoner"],
      active_agents: count("pi").length,
      profile_path: "~/.config/workshop/profile",
      env: [],
    },
  ];
}

export function demodashboard(data: Snapshot, groupid?: string): Dashboard {
  return computedashboard(data, groupid);
}

export function actions(item: Task): Action[] {
  switch (item.status) {
    case "open":
    case "repairing":
      return ["submit", "cancel"];
    case "submitted":
      return ["verify", "reject", "cancel"];
    case "verified":
      return ["settle", "cancel"];
    case "rejected":
      return item.repair_count < item.repair_budget ? ["repair", "cancel"] : ["cancel"];
    default:
      return [];
  }
}

export function transition(item: Task, action: Action): Task {
  if (!actions(item).includes(action)) throw new Error("Unavailable transition");
  const states: Record<Action, Taskstatus> = {
    submit: "submitted",
    verify: "verified",
    reject: "rejected",
    repair: "repairing",
    settle: "settled",
    cancel: "cancelled",
  };
  return { ...item, status: states[action], repair_count: item.repair_count + Number(action === "repair") };
}

export function demodaemon(): Daemonstatus {
  return {
    status: "ready",
    version: "0.1.0",
    host: "workshop.perish",
    harnesses: ["codex", "antigravity", "pi"],
    boot_id: "demo-boot",
    pid: 1,
    started_at: at,
    upgrade_available: true,
    binary_changed: true,
    web_changed: false,
    upgrade_state: "idle",
    active_agents: 0,
    busy_agents: 0,
    busy_names: [],
    upgrade_error: null,
  };
}
