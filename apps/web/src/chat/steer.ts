import type { Agent, Turn, Turnsteer } from "@workshop/client";

const marker = "\n\n[Steer] ";
const pending = "pending-";

export interface Split {
  prompt: string;
  steers: Turnsteer[];
}

export function splitprompt(turn: Turn): Split {
  if (turn.steers?.length) return { prompt: turn.prompt, steers: turn.steers };
  if (!turn.prompt.includes(marker)) return { prompt: turn.prompt, steers: [] };
  const [prompt, ...rest] = turn.prompt.split(marker);
  const steers = rest
    .map((text) => text.trim())
    .filter(Boolean)
    .map(
      (text, index): Turnsteer => ({
        id: "legacy-" + turn.id + "-" + index,
        origin: "human",
        source_label: "Operator",
        source_ref: null,
        text,
        sent_at: turn.started_at,
        tool_index: 0,
      }),
    );
  return { prompt, steers };
}

export function queued(steer: Turnsteer) {
  return steer.id.startsWith(pending);
}

export function steering(turn: Turn, steers: Turnsteer[], live: boolean) {
  const last = steers.at(-1);
  if (!live || !last) return false;
  return queued(last) || turn.tools.length <= last.tool_index;
}

export function pushsteer(turn: Turn, text: string, id: string, sent = new Date().toISOString()): Turn {
  const steer: Turnsteer = {
    id: pending + id,
    origin: "human",
    source_label: "Operator",
    source_ref: null,
    text,
    sent_at: sent,
    tool_index: turn.tools.length,
    output_offset: turn.output.length,
  };
  return { ...turn, steers: [...(turn.steers ?? []), steer] };
}

export function openturn(turns: Record<string, Turn>, agent: Agent): Turn | undefined {
  const id = agent.active_lease;
  return id ? turns[id] : undefined;
}

export type Segment =
  | { kind: "agent"; key: string; text: string; tail: boolean }
  | { kind: "steer"; key: string; steer: Turnsteer; pending: boolean }
  | {
      kind: "guard";
      key: string;
      items: Turnsteer[];
      count: number;
      steps: number[];
      latest: Turnsteer;
      first: string;
      last: string;
      pending: boolean;
      strong: boolean;
    };

function guardsource(steer: Turnsteer) {
  return steer.source_label?.startsWith("guard:") ? steer.source_label : undefined;
}

function step(steer: Turnsteer) {
  const match = /\bstep\s+(\d+)\b/i.exec(steer.text);
  return match ? Number(match[1]) : undefined;
}

function guardsegment(items: Turnsteer[], pending: boolean): Segment {
  const latest = items.at(-1)!;
  return {
    kind: "guard",
    key: "guard-" + items[0].id,
    items,
    count: items.length,
    steps: items.map(step).filter((value): value is number => value !== undefined),
    latest,
    first: items[0].sent_at,
    last: latest.sent_at,
    pending,
    strong: items.length > 1 || /strong|escalat|urgent/i.test(latest.text),
  };
}

function issteer(row: Segment): row is Extract<Segment, { kind: "steer" }> {
  return row.kind === "steer";
}

function stackguards(rows: Segment[]) {
  const result: Segment[] = [];
  for (const row of rows) {
    const previous = result.at(-1);
    const current = issteer(row) ? row : undefined;
    const source = current ? guardsource(current.steer) : undefined;
    if (source && current && previous && issteer(previous) && guardsource(previous.steer) === source) {
      result[result.length - 1] = guardsegment([previous.steer, current.steer], previous.pending || current.pending);
    } else if (source && previous?.kind === "guard" && guardsource(previous.latest) === source) {
      result[result.length - 1] = guardsegment(
        [...previous.items, current!.steer],
        previous.pending || current!.pending,
      );
    } else if (source && current) {
      result.push(guardsegment([current.steer], current.pending));
    } else if (row.kind === "agent" && !row.tail && !row.text.trim() && previous?.kind === "guard") {
      continue;
    } else {
      result.push(row);
    }
  }
  return result;
}

function anchored(steers: Turnsteer[]) {
  return steers.every((steer) => typeof steer.output_offset === "number");
}

export function segments(turn: Turn, live: boolean): Segment[] {
  const steers = splitprompt(turn).steers;
  const last = steers.length - 1;
  const waiting = steering(turn, steers, live);
  const rows: Segment[] = [];
  let cursor = 0;
  if (steers.length && !anchored(steers)) {
    steers.forEach((steer, index) =>
      rows.push({ kind: "steer", key: steer.id, steer, pending: index === last && waiting }),
    );
    rows.push({ kind: "agent", key: "tail", text: turn.output, tail: true });
    return stackguards(rows);
  }
  steers.forEach((steer, index) => {
    const offset = Math.min(Math.max(steer.output_offset ?? 0, cursor), turn.output.length);
    const text = turn.output.slice(cursor, offset);
    if (text.trim()) rows.push({ kind: "agent", key: "part-" + index, text, tail: false });
    rows.push({ kind: "steer", key: steer.id, steer, pending: index === last && waiting });
    cursor = offset;
  });
  const text = turn.output.slice(cursor);
  if (!steers.length || text.trim() || live || turn.error || turn.tools.length) {
    rows.push({ kind: "agent", key: "tail", text, tail: true });
  }
  return stackguards(rows);
}
