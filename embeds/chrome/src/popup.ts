import "./chrome.js";
import "./popup.css";
import { type Bridge, cleanurl, defaulturl } from "./protocol.js";

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`missing element: ${id}`);
  return found as T;
}

function render(bridge: Bridge): void {
  const badge = element<HTMLSpanElement>("badge");
  const detail = element<HTMLParagraphElement>("detail");
  const tabs = element<HTMLSpanElement>("tabs");
  const version = element<HTMLSpanElement>("version");
  badge.dataset.state = bridge.state;
  badge.textContent = bridge.state[0].toUpperCase() + bridge.state.slice(1);
  tabs.textContent = `${bridge.tabs.length} tab${bridge.tabs.length === 1 ? "" : "s"}`;
  version.textContent = `v${bridge.version}`;
  if (bridge.state === "connected") {
    detail.textContent = `Connected to ${bridge.apiUrl}`;
    return;
  }
  if (bridge.last_error) {
    detail.textContent = bridge.last_error;
    return;
  }
  detail.textContent = `Waiting on ${bridge.apiUrl}`;
}

async function refresh(): Promise<void> {
  const bridge = (await chrome.runtime.sendMessage({ action: "status" })) as Bridge;
  render(bridge);
}

async function boot(): Promise<void> {
  const url = element<HTMLInputElement>("url");
  const token = element<HTMLInputElement>("token");
  const form = element<HTMLFormElement>("form");
  const reconnect = element<HTMLButtonElement>("reconnect");
  const stored = await chrome.storage.local.get(["apiUrl", "token"]);
  url.value = cleanurl(stored.apiUrl ?? defaulturl);
  token.value = typeof stored.token === "string" ? stored.token : "";
  await refresh();

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    await chrome.storage.local.set({ apiUrl: cleanurl(url.value), token: token.value.trim() });
    const bridge = (await chrome.runtime.sendMessage({ action: "reconnect" })) as Bridge;
    render(bridge);
  });

  reconnect.addEventListener("click", async () => {
    const bridge = (await chrome.runtime.sendMessage({ action: "reconnect" })) as Bridge;
    render(bridge);
  });
}

void boot();
