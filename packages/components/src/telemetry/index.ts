import { getContext, setContext } from "svelte";

export type Telemetryevent = {
  component: string;
  action: string;
  label?: string;
  track?: string;
  surface?: string;
  "group_id"?: string | null;
  "duration_ms"?: number;
  ts: string;
};

export type Telemetryscope = {
  surface?: string;
  view?: string;
  "group_id"?: string | null;
};

type Scopereader = () => Telemetryscope;

export type Telemetrysink = (events: Telemetryevent[]) => void | Promise<void>;

const contextkey = Symbol("workshop.telemetry");
const noop: Telemetrysink = () => {};
let sink: Telemetrysink = noop;
let buffer: Telemetryevent[] = [];
let timer: ReturnType<typeof setTimeout> | undefined;

export function settelemetry(next: Telemetrysink | null) {
  sink = next ?? noop;
}

export function telemetry(event: Omit<Telemetryevent, "ts">) {
  const next: Telemetryevent = {
    component: event.component,
    action: event.action,
    ...(event.label !== undefined ? { label: event.label } : {}),
    ...(event.track !== undefined ? { track: event.track } : {}),
    ...(event.surface !== undefined ? { surface: event.surface } : {}),
    ...(event.group_id !== undefined ? { group_id: event.group_id } : {}),
    ...(event.duration_ms !== undefined ? { duration_ms: event.duration_ms } : {}),
    ts: new Date().toISOString(),
  };
  buffer.push(next);
  if (!timer) timer = setTimeout(flush, 100);
}

export function flush() {
  const batch = buffer;
  buffer = [];
  if (timer) clearTimeout(timer);
  timer = undefined;
  if (batch.length) void Promise.resolve(sink(batch)).catch(() => {});
}

export function telemetryscope(input: Telemetryscope | Scopereader): Telemetryscope {
  const read: Scopereader = typeof input === "function" ? input : () => input;
  let parent: Scopereader | undefined;
  try {
    parent = getContext<Scopereader | undefined>(contextkey);
  } catch {}
  const merged: Scopereader = () => {
    const base = parent?.() ?? {};
    const next = read();
    const surface = next.surface ?? next.view ?? base.surface ?? base.view;
    const groupid = next.group_id !== undefined ? next.group_id : base.group_id;
    return {
      ...(surface !== undefined ? { surface } : {}),
      ...(groupid !== undefined ? { group_id: groupid } : {}),
    };
  };
  try {
    setContext(contextkey, merged);
  } catch {}
  return merged();
}

export function bindtelemetry() {
  let read: Scopereader | undefined;
  try {
    read = getContext<Scopereader | undefined>(contextkey);
  } catch {}
  return (event: Omit<Telemetryevent, "ts">) => {
    const scope = read?.();
    const surface = event.surface ?? scope?.surface ?? scope?.view;
    const groupid = event.group_id !== undefined ? event.group_id : scope?.group_id;
    telemetry({
      ...event,
      ...(surface !== undefined ? { surface } : {}),
      ...(groupid !== undefined ? { group_id: groupid } : {}),
    });
  };
}

if (typeof window !== "undefined") {
  window.addEventListener("pagehide", flush);
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") flush();
  });
}
