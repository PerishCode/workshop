import "./chrome.js";
import { dispatch, ensureprobe, listtabs } from "./commands.js";
import {
  type Bridge,
  cleanurl,
  defaulturl,
  type Hello,
  inspectable,
  type Outgoing,
  parsebootstrap,
  parserequest,
  type Settings,
  type State,
  wsurl,
} from "./protocol.js";

let socket: WebSocket | null = null;
let state: State = "disconnected";
let currenturl = defaulturl;
let token = "";
let connectedat: string | null = null;
let lasterror: string | null = null;
let retry: ReturnType<typeof setTimeout> | null = null;
let heartbeat: ReturnType<typeof setInterval> | null = null;
let backoff = 1000;

async function bootstrap(): Promise<Settings | null> {
  const url = chrome.runtime.getURL?.("bootstrap.json");
  if (!url) return null;
  try {
    const res = await fetch(url);
    if (!res.ok) return null;
    const parsed = parsebootstrap(await res.json());
    if (!parsed) return null;
    await chrome.storage.local.set({ apiUrl: parsed.apiUrl, token: parsed.token });
    return parsed;
  } catch {
    return null;
  }
}

async function settings(): Promise<Settings> {
  const raw = await chrome.storage.local.get(["apiUrl", "token"]);
  const hasurl = typeof raw.apiUrl === "string" && raw.apiUrl.trim().length > 0;
  const stored = typeof raw.token === "string" ? raw.token.trim() : "";
  if (hasurl || stored) {
    return { apiUrl: cleanurl(raw.apiUrl), token: stored };
  }
  const seeded = await bootstrap();
  if (seeded) return seeded;
  return { apiUrl: defaulturl, token: "" };
}

function send(frame: Outgoing): void {
  if (!socket || socket.readyState !== WebSocket.OPEN) return;
  socket.send(JSON.stringify(frame));
}

async function announce(): Promise<void> {
  if (!socket || socket.readyState !== WebSocket.OPEN) return;
  const tabs = await listtabs(chrome);
  const frame: Hello = {
    type: "hello",
    extension_id: chrome.runtime.id,
    version: chrome.runtime.getManifest().version,
    tabs,
  };
  send(frame);
}

function stop(): void {
  if (retry) {
    clearTimeout(retry);
    retry = null;
  }
  if (heartbeat) {
    clearInterval(heartbeat);
    heartbeat = null;
  }
  if (socket) {
    const active = socket;
    socket = null;
    active.onopen = null;
    active.onmessage = null;
    active.onerror = null;
    active.onclose = null;
    try {
      active.close();
    } catch {
      state = "disconnected";
    }
  }
}

function schedule(): void {
  if (retry) return;
  const delay = backoff;
  backoff = Math.min(30000, backoff * 2);
  retry = setTimeout(() => {
    retry = null;
    void connect();
  }, delay);
}

async function handle(raw: string): Promise<void> {
  const msg = parserequest(raw);
  if (!msg) return;
  if (msg === "ping") {
    send({ type: "pong" });
    return;
  }
  try {
    const data = await dispatch(chrome, msg);
    send({ type: "response", data: { id: msg.id, ok: true, data } });
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    send({ type: "response", data: { id: msg.id, ok: false, error: message } });
  }
}

async function connect(force = false): Promise<void> {
  if (force) stop();
  if (socket && (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING)) return;
  const loaded = await settings();
  currenturl = loaded.apiUrl;
  token = loaded.token;
  let target: string;
  try {
    target = wsurl(currenturl, token);
  } catch (err) {
    state = "error";
    lasterror = err instanceof Error ? err.message : String(err);
    return;
  }
  state = "connecting";
  lasterror = null;
  const ws = new WebSocket(target);
  socket = ws;
  ws.onopen = () => {
    if (socket !== ws) return;
    state = "connected";
    connectedat = new Date().toISOString();
    lasterror = null;
    backoff = 1000;
    void announce();
    if (heartbeat) clearInterval(heartbeat);
    heartbeat = setInterval(() => send({ type: "ping" }), 20000);
  };
  ws.onmessage = (event) => {
    if (socket !== ws || typeof event.data !== "string") return;
    void handle(event.data);
  };
  ws.onerror = () => {
    if (socket !== ws) return;
    state = "error";
    lasterror = "websocket connection failed";
  };
  ws.onclose = (event) => {
    if (socket !== ws) return;
    socket = null;
    if (heartbeat) {
      clearInterval(heartbeat);
      heartbeat = null;
    }
    state = event.wasClean ? "disconnected" : "error";
    connectedat = null;
    if (!event.wasClean && !lasterror) lasterror = `closed (${event.code})`;
    schedule();
  };
}

async function status(): Promise<Bridge> {
  const tabs = await listtabs(chrome);
  return {
    state,
    apiUrl: currenturl,
    has_token: Boolean(token),
    connected_at: connectedat,
    last_error: lasterror,
    tabs,
    version: chrome.runtime.getManifest().version,
  };
}

chrome.runtime.onMessage.addListener((message, sender, reply) => {
  void sender;
  const action = (message as { action?: string } | null)?.action;
  if (action === "status") {
    void status().then(reply);
    return true;
  }
  if (action === "reconnect") {
    void connect(true).then(() => status().then(reply));
    return true;
  }
  return false;
});

chrome.storage.onChanged.addListener((changes, area) => {
  void changes;
  if (area === "local") void connect(true);
});

chrome.tabs.onUpdated.addListener((id, info, tab) => {
  if (info.status === "loading" && tab.url && inspectable(tab.url)) {
    void ensureprobe(chrome, id).catch(() => {});
  }
  if (info.status === "complete") void announce();
});

chrome.tabs.onRemoved.addListener(() => void announce());
chrome.tabs.onActivated.addListener(() => void announce());

chrome.alarms?.create("keepalive", { periodInMinutes: 0.5 });
chrome.alarms?.onAlarm.addListener((alarm) => {
  if (alarm.name !== "keepalive") return;
  if (socket && socket.readyState === WebSocket.OPEN) send({ type: "ping" });
  else void connect();
});

chrome.runtime.onInstalled?.addListener(() => void connect(true));
chrome.runtime.onStartup?.addListener(() => void connect(true));

void connect();
