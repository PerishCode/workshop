import type {
  Channeldraft,
  Channelmetric,
  Channeloverview,
  Channelrule,
  Channelstatus,
  Channelthreadpage,
  Channelthreadquery,
  Channelthreadspage,
  Channelthreadsquery,
  Chatprofile,
  Chatprofilepatch,
  Circuitmode,
  Dashboardwindow,
  Personprofile,
  Personupsert,
} from "@workshop/client";
import type { Store } from "../lib/store";
import { demooverview, demorules, emptyoverview } from "./demo";
import { isunavailable, recountsummary } from "./metrics";
import { demothread, demothreads, findmuterule } from "./mirror";

export interface Channelstate {
  status: "ready" | "unavailable" | "error";
  overview: Channeloverview;
  message?: string;
}

export interface Rulesresult {
  rules: Channelrule[];
  unavailable: boolean;
}
export async function loaddrafts(store: Store | undefined, id: string): Promise<Channeldraft[]> {
  if (!store?.api) return [];
  try {
    return await store.api.listChannelDrafts(id, { limit: 20 });
  } catch {
    return [];
  }
}

export async function loadoverview(store: Store | undefined, window: Dashboardwindow = "24h"): Promise<Channelstate> {
  if (!store?.api) {
    return { status: "ready", overview: demooverview(window) };
  }
  try {
    const overview = await store.api.channelOverview(window);
    return { status: "ready", overview };
  } catch (error) {
    if (isunavailable(error)) {
      return {
        status: "unavailable",
        overview: emptyoverview(window),
        message: "Channels overview endpoint is not available on this workshopd version.",
      };
    }
    return {
      status: "error",
      overview: emptyoverview(window),
      message: error instanceof Error ? error.message : String(error),
    };
  }
}

export async function loadrules(store: Store | undefined, id: string): Promise<Rulesresult> {
  if (!store?.api) {
    return { rules: demorules(id), unavailable: false };
  }
  try {
    const response = await store.api.channelRules(id);
    return { rules: response.rules ?? [], unavailable: false };
  } catch (error) {
    if (isunavailable(error)) return { rules: [], unavailable: true };
    return { rules: [], unavailable: false };
  }
}

export async function switchcircuit(
  store: Store | undefined,
  overview: Channeloverview,
  id: string,
  mode: Circuitmode,
): Promise<Channeloverview | null> {
  try {
    let floor: number | undefined;
    if (store?.api) {
      const updated = await store.api.updateChannelCircuit(id, { mode });
      floor = updated.config.quota_floor_pct;
    }
    const channels = overview.channels.map((row) =>
      row.id === id ? { ...row, circuit_mode: mode, quota_floor_pct: floor ?? row.quota_floor_pct } : row,
    );
    store?.notify(`Circuit mode set to ${mode}`);
    return { ...overview, channels };
  } catch (error) {
    store?.notify(error instanceof Error ? error.message : String(error), true);
    return null;
  }
}

export async function togglechannel(
  store: Store | undefined,
  overview: Channeloverview,
  channel: Channelmetric,
): Promise<Channeloverview | null> {
  const paused = channel.status === "paused";
  try {
    let status: Channelstatus = paused ? "connected" : "paused";
    let connected = paused;
    if (store?.api) {
      const response = paused ? await store.api.resumeChannel(channel.id) : await store.api.pauseChannel(channel.id);
      status = response.channel.status;
      connected = status === "connected";
    }
    const channels = overview.channels.map((row) => (row.id === channel.id ? { ...row, status, connected } : row));
    store?.notify(paused ? "Channel resumed" : "Channel paused");
    return { ...overview, summary: recountsummary(overview.summary, channels), channels };
  } catch (error) {
    store?.notify(error instanceof Error ? error.message : String(error), true);
    return null;
  }
}

export interface Threadsresult {
  page: Channelthreadspage;
  unavailable: boolean;
  message?: string;
}

export interface Threadresult {
  page: Channelthreadpage | null;
  unavailable: boolean;
  message?: string;
}

export async function loadthreads(
  store: Store | undefined,
  id: string,
  query: Channelthreadsquery = {},
): Promise<Threadsresult> {
  if (!store?.api) {
    return { page: demothreads(id), unavailable: false };
  }
  try {
    const page = await store.api.listChannelThreads(id, query);
    return { page, unavailable: false };
  } catch (error) {
    if (isunavailable(error)) {
      return {
        page: { channel_id: id, threads: [], next_cursor: null, prev_cursor: null, has_more: false },
        unavailable: true,
        message: "Channel threads endpoint is unavailable on this daemon version.",
      };
    }
    return {
      page: { channel_id: id, threads: [], next_cursor: null, prev_cursor: null, has_more: false },
      unavailable: false,
      message: error instanceof Error ? error.message : String(error),
    };
  }
}

export async function loadthread(
  store: Store | undefined,
  id: string,
  chat: string,
  query: Channelthreadquery = {},
): Promise<Threadresult> {
  if (!store?.api) {
    return { page: demothread(id, chat), unavailable: false };
  }
  try {
    const page = await store.api.getChannelThread(id, chat, query);
    return {
      page: {
        ...page,
        has_older: page.has_older ?? Boolean(page.prev_cursor),
        retention_days: page.retention_days ?? 14,
      },
      unavailable: false,
    };
  } catch (error) {
    if (isunavailable(error)) {
      return {
        page: null,
        unavailable: true,
        message: "Channel thread timeline endpoint is unavailable on this daemon version.",
      };
    }
    return {
      page: null,
      unavailable: false,
      message: error instanceof Error ? error.message : String(error),
    };
  }
}

export async function togglethreadmute(
  store: Store | undefined,
  channelid: string,
  chatid: string,
  rules: Channelrule[],
): Promise<{ rules: Channelrule[]; muted: boolean } | null> {
  const existing = findmuterule(rules, chatid);
  try {
    if (existing) {
      if (store?.api) await store.api.deleteChannelRule(channelid, existing.id);
      store?.notify("Thread unmuted");
      return { rules: rules.filter((row) => row.id !== existing.id), muted: false };
    }
    let created: Channelrule = {
      id: `demo-mute-${chatid}`,
      channel_id: channelid,
      priority: 5,
      enabled: true,
      chat_id: chatid,
      action: { type: "drop_silent" },
      cooldown_secs: 0,
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    };
    if (store?.api) {
      const payload = {
        priority: 5,
        enabled: true,
        chat_id: chatid,
        action: { type: "drop_silent" as const },
        cooldown_secs: 0,
      };
      created = (await store.api.createChannelRule(channelid, payload)).rule;
    }
    store?.notify("Thread muted (drop silent)");
    return { rules: [...rules, created], muted: true };
  } catch (error) {
    store?.notify(error instanceof Error ? error.message : String(error), true);
    return null;
  }
}

export async function setthreadtags(
  store: Store | undefined,
  channelid: string,
  chatid: string,
  tags: string[],
): Promise<string[] | null> {
  try {
    const next = store?.api ? (await store.api.setThreadTags(channelid, chatid, tags)).tags : tags;
    store?.notify("Thread tags updated");
    return next;
  } catch (error) {
    store?.notify(`Thread tags could not be saved: ${error instanceof Error ? error.message : String(error)}`, true);
    return null;
  }
}

export interface Profileresult<T> {
  profile: T | null;
  error?: string;
}

export async function savepersonprofile(
  store: Store | undefined,
  payload: Personupsert,
): Promise<Profileresult<Personprofile>> {
  const clean: Personupsert = { ...payload, trust: "verified" };
  if (!store?.api) {
    const profile: Personprofile = {
      handle: clean.handle?.trim() || "contact",
      name: clean.name?.trim() || clean.handle?.trim() || "Contact",
      nickname: clean.clear_nickname ? null : (clean.nickname ?? null),
      pronoun: clean.pronoun ?? null,
      role: clean.role ?? null,
      domains: clean.domains ?? [],
      collaboration_scope: clean.collaboration_scope ?? null,
      trust: "verified",
      feishu_open_id: clean.feishu_open_id ?? null,
      feishu_p2p_chat_id: clean.feishu_p2p_chat_id ?? null,
    };
    store?.notify("联系人档案已保存");
    return { profile };
  }
  try {
    const profile = await store.api.upsertPerson(clean);
    store.notify("联系人档案已保存");
    return { profile: { ...profile, trust: profile.trust ?? "verified" } };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    store.notify(`保存联系人档案失败：${message}`, true);
    return { profile: null, error: message };
  }
}

export async function savethreadprofile(
  store: Store | undefined,
  channelid: string,
  chatid: string,
  payload: Chatprofilepatch,
): Promise<Profileresult<Chatprofile>> {
  const clean: Chatprofilepatch = { ...payload, trust: "verified" };
  if (!store?.api) {
    const profile: Chatprofile = {
      kind: clean.kind ?? null,
      purpose: clean.purpose ?? null,
      tags: clean.tags ?? [],
      linked_group_id: clean.linked_group_id ?? null,
      trust: "verified",
    };
    store?.notify("群聊档案已保存");
    return { profile };
  }
  try {
    const saved = await store.api.updateThreadProfile(channelid, chatid, clean);
    store.notify("群聊档案已保存");
    return { profile: { ...saved.chat_profile, trust: saved.chat_profile.trust ?? "verified" } };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    store.notify(`保存群聊档案失败：${message}`, true);
    return { profile: null, error: message };
  }
}
