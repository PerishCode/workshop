export const defaulturl = "https://workshop.perish";

export const commands = ["tabs", "dom", "console", "network", "screenshot", "navigate", "reload"] as const;

export type Command = (typeof commands)[number];

export type Tab = {
  id: number;
  url: string;
  title: string;
  active: boolean;
  "window_id"?: number;
};

export type Request = {
  id: string;
  command: Command;
  "tab_id"?: number;
  url?: string;
  selector?: string;
  "max_chars"?: number;
};

export type Hello = {
  type: "hello";
  "extension_id": string;
  version: string;
  tabs: Tab[];
};

export type Response = {
  type: "response";
  data: {
    id: string;
    ok: boolean;
    data?: unknown;
    error?: string;
  };
};

export type Ping = {
  type: "ping";
};

export type Pong = {
  type: "pong";
};

export type Outgoing = Hello | Response | Ping | Pong;

export type Settings = {
  "apiUrl": string;
  token: string;
};

export type State = "disconnected" | "connecting" | "connected" | "error";

export type Bridge = {
  state: State;
  "apiUrl": string;
  "has_token": boolean;
  "connected_at": string | null;
  "last_error": string | null;
  tabs: Tab[];
  version: string;
};

export function cleanurl(raw: unknown): string {
  if (typeof raw !== "string") return defaulturl;
  const trimmed = raw.trim().replace(/\/+$/, "");
  return trimmed || defaulturl;
}

export function parsebootstrap(raw: unknown): Settings | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const record = raw as Record<string, unknown>;
  const hasurl = typeof record.apiUrl === "string" && record.apiUrl.trim().length > 0;
  const token = typeof record.token === "string" ? record.token.trim() : "";
  if (!hasurl && !token) return null;
  return { apiUrl: cleanurl(record.apiUrl), token };
}

export function wsurl(base: string, token = ""): string {
  const parsed = new URL(cleanurl(base));
  if (parsed.protocol === "https:") parsed.protocol = "wss:";
  else if (parsed.protocol === "http:") parsed.protocol = "ws:";
  else throw new Error(`unsupported protocol: ${parsed.protocol}`);
  parsed.pathname = "/api/v1/browser/stream";
  parsed.search = "";
  const trimmed = token.trim();
  if (trimmed) parsed.searchParams.set("token", trimmed);
  return parsed.toString();
}

export function inspectable(url: string): boolean {
  try {
    const parsed = new URL(url);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

export function iscommand(value: unknown): value is Command {
  return typeof value === "string" && (commands as readonly string[]).includes(value);
}

export function parserequest(raw: string): Request | "ping" | null {
  if (raw.trim() === "ping") return "ping";
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return null;
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return null;
  const record = parsed as Record<string, unknown>;
  if (record.type === "ping" || "ping" in record) return "ping";
  const payload = unwrap(record);
  if (!payload) return null;
  const id = payload.id;
  const command = payload.command;
  if (typeof id !== "string" || !id || !iscommand(command)) return null;
  const out: Request = { id, command };
  if (typeof payload.tab_id === "number" && Number.isFinite(payload.tab_id)) out.tab_id = payload.tab_id;
  if (typeof payload.url === "string") out.url = payload.url;
  if (typeof payload.selector === "string") out.selector = payload.selector;
  if (typeof payload.max_chars === "number" && Number.isFinite(payload.max_chars)) out.max_chars = payload.max_chars;
  return out;
}

function unwrap(record: Record<string, unknown>): Record<string, unknown> | null {
  if (record.type === "request") {
    if (record.data && typeof record.data === "object" && !Array.isArray(record.data)) {
      return record.data as Record<string, unknown>;
    }
    return record;
  }
  if (record.request && typeof record.request === "object" && !Array.isArray(record.request)) {
    return record.request as Record<string, unknown>;
  }
  if (typeof record.id === "string" && typeof record.command === "string") return record;
  return null;
}

export function truncate(text: string, max = 12000): { value: string; truncated: boolean } {
  const limit = clampchars(max);
  if (text.length <= limit) return { value: text, truncated: false };
  return { value: text.slice(0, limit), truncated: true };
}

export function clampchars(raw?: number): number {
  if (typeof raw !== "number" || !Number.isFinite(raw)) return 12000;
  return Math.max(100, Math.min(200000, Math.floor(raw)));
}

export function pushcapped<T>(items: T[], item: T, limit = 200): void {
  items.push(item);
  while (items.length > limit) items.shift();
}

export function stripscreenshot(dataurl: string): string {
  const prefix = "data:image/png;base64,";
  if (dataurl.startsWith(prefix)) return dataurl.slice(prefix.length);
  const comma = dataurl.indexOf(",");
  return comma === -1 ? dataurl : dataurl.slice(comma + 1);
}
