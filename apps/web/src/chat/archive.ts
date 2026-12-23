import type { Agent, Task, Turn } from "@workshop/client";

export const grace = 120_000;

export type Bucket = "visible" | "finished" | "retired";

export interface Split {
  visible: Agent[];
  hidden: Agent[];
  retired: Agent[];
  temp?: Agent;
  entries: Agent[];
}

const residenttags = new Set(["system:leader", "resident", "persistent", "standing"]);
const activestates = new Set(["started", "streaming", "queued"]);

export function resident(agent: Pick<Agent, "id" | "tags">, leader?: string | null): boolean {
  if (leader && agent.id === leader) return true;
  for (const tag of agent.tags ?? []) {
    const low = tag.trim().toLowerCase();
    if (residenttags.has(low) || low.startsWith("secretary:")) return true;
  }
  return false;
}

export function running(state: string): boolean {
  return activestates.has(state.toLowerCase());
}

export function opentask(agent: Pick<Agent, "id">, tasks: Array<Pick<Task, "assignee_agent_id" | "status">>): boolean {
  return tasks.some((task) => {
    if (task.assignee_agent_id !== agent.id) return false;
    const status = String(task.status).toLowerCase();
    return status === "open" || status === "in_progress";
  });
}

function parse(raw?: string | null): number {
  if (!raw) return 0;
  const value = Date.parse(raw);
  return Number.isFinite(value) ? value : 0;
}

export function latest(agent: Agent, tasks: Task[], turns: Turn[]): number {
  let max = parse(agent.created_at);
  for (const task of tasks) {
    if (task.assignee_agent_id !== agent.id) continue;
    max = Math.max(
      max,
      parse(task.updated_at),
      parse(task.settled_at),
      parse(task.submitted_at),
      parse(task.started_at),
      parse(task.created_at),
    );
  }
  for (const turn of turns) {
    if (turn.agent_id !== agent.id) continue;
    max = Math.max(max, parse(turn.ended_at), parse(turn.started_at));
  }
  return max;
}

export function graceful(agent: Agent, tasks: Task[], turns: Turn[], now = Date.now()): boolean {
  if (agent.retired_at) return false;
  const stamp = latest(agent, tasks, turns);
  return stamp > 0 && now - stamp <= grace;
}

export function bucket(
  agent: Agent,
  leader: string | null | undefined,
  tasks: Task[],
  turns: Turn[],
  now = Date.now(),
): Bucket {
  if (agent.retired_at) return "retired";
  if (resident(agent, leader)) return "visible";
  if (running(agent.turn_state)) return "visible";
  if (opentask(agent, tasks)) return "visible";
  if (graceful(agent, tasks, turns, now)) return "visible";
  return "finished";
}

export function partition(
  agents: Agent[],
  leader: string | null | undefined,
  tasks: Task[],
  turns: Turn[],
  focus?: string,
  now = Date.now(),
): Split {
  const visible: Agent[] = [];
  const hidden: Agent[] = [];
  const retired: Agent[] = [];
  for (const agent of agents) {
    const kind = bucket(agent, leader, tasks, turns, now);
    if (kind === "retired") retired.push(agent);
    else if (kind === "finished") hidden.push(agent);
    else visible.push(agent);
  }
  const temp = focus
    ? (hidden.find((item) => item.id === focus) ?? retired.find((item) => item.id === focus))
    : undefined;
  const entries = temp ? [...visible, temp] : visible;
  return { visible, hidden, retired, temp, entries };
}
