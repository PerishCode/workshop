import * as wire from "@workshop/client";
export { load, type Loaded } from "./load";
import { at, demodashboard, demodaemon, demoharnesses, demoquota, fixture } from "./fixture";
import { demoprobe } from "../dock/demo";
import { cancellation, decide, escalation, resolution } from "../dock/decide";
import { openturn, pushsteer } from "../chat/steer";
import * as hints from "../views/group/hints";
import { patchgroup } from "../window/charter";
import { active, systags } from "./format";
import { filter, options, view } from "../chat/view";
export { filter, options, view };
import { reconnect, type Reconnect, type Upgrademode, upgradeplan } from "./daemon";
import { attachstream, getrecorder, type Streamhandle } from "../recorder";
export { reconnect, type Reconnect, type Upgrademode };
export class Store {
  private live?: Streamhandle;
  private serial = 0;
  private epoch = 0;
  private prefseq = 0;
  private current = { group: "", agent: "" };
  private aborts = new Map<string, AbortController>();
  constructor(
    public data = fixture(),
    readonly api?: wire.WorkshopClient,
    readonly publish: (data: wire.Snapshot) => void = () => {},
    readonly notify: (message: string, error?: boolean) => void = () => {},
  ) {}
  id() {
    return "demo-" + ++this.serial;
  }
  listen(status: (online: boolean) => void) {
    if (!this.api) return;
    this.close();
    const apply = (events: wire.Envelope[]) => {
      const next = wire.applybatch(this.data, events);
      if (next !== this.data) this.publish((this.data = next));
    };
    this.live = attachstream(this.api.base, this.data.seq, status, apply, getrecorder);
  }
  resync(seq: number) {
    this.live?.resync(seq);
  }
  close() {
    this.live?.close();
    this.live = undefined;
    for (const controller of this.aborts.values()) controller.abort();
    this.aborts.clear();
  }
  select(group: string, agent = "") {
    if (this.current.group === group && this.current.agent === agent) return;
    this.current = { group, agent };
    this.epoch += 1;
    for (const controller of this.aborts.values()) controller.abort();
    this.aborts.clear();
    const cleaned = wire.clearloading(this.data);
    if (cleaned !== this.data) this.publish((this.data = cleaned));
  }
  private async fetchturns(group: string, agent: string, query: wire.Turnquery, mode: wire.Pagemode) {
    if (!this.api) return false;
    const key = "turns:" + mode + ":" + agent;
    if (this.aborts.has(key)) return false;
    const stamp = this.epoch;
    const controller = new AbortController();
    this.aborts.set(key, controller);
    this.publish((this.data = wire.setturnloading(this.data, agent, mode, true)));
    try {
      const page = await this.api.getTurns(group, { agent_id: agent, limit: 30, ...query, signal: controller.signal });
      if (stamp !== this.epoch) return false;
      this.publish((this.data = wire.applyturnpage(this.data, agent, page, mode)));
      return true;
    } catch (error) {
      if (stamp === this.epoch && !controller.signal.aborted) {
        this.publish((this.data = wire.setturnloading(this.data, agent, mode, false)));
        this.notify(error instanceof Error ? error.message : String(error), true);
      }
      return false;
    } finally {
      if (this.aborts.get(key) === controller) this.aborts.delete(key);
    }
  }
  private async fetchposts(group: string, query: wire.Postquery, mode: wire.Pagemode) {
    if (!this.api) return false;
    const key = "posts:" + mode + ":" + group;
    if (this.aborts.has(key)) return false;
    const stamp = this.epoch;
    const controller = new AbortController();
    this.aborts.set(key, controller);
    this.publish((this.data = wire.setpostloading(this.data, group, mode, true)));
    try {
      const page = await this.api.getPosts(group, { limit: 50, ...query, signal: controller.signal });
      if (stamp !== this.epoch) return false;
      this.publish((this.data = wire.applypostpage(this.data, group, page, mode)));
      return true;
    } catch (error) {
      if (stamp === this.epoch && !controller.signal.aborted) {
        this.publish((this.data = wire.setpostloading(this.data, group, mode, false)));
        this.notify(error instanceof Error ? error.message : String(error), true);
      }
      return false;
    } finally {
      if (this.aborts.get(key) === controller) this.aborts.delete(key);
    }
  }
  loadturns(group: string, agent: string) {
    const win = this.data.turnwindows[agent];
    if (win?.loaded || win?.loadingolder) return Promise.resolve(false);
    return this.fetchturns(group, agent, {}, "init");
  }
  loadolderturns(group: string, agent: string) {
    const win = this.data.turnwindows[agent];
    if (!win || win.loadingolder || !win.hasolder || win.oldest === null) return Promise.resolve(false);
    return this.fetchturns(group, agent, { before: win.oldest }, "older");
  }
  loadnewerturns(group: string, agent: string) {
    const win = this.data.turnwindows[agent];
    if (!win || win.loadingnewer || !win.hasnewer || win.newest === null) return Promise.resolve(false);
    return this.fetchturns(group, agent, { after: win.newest }, "newer");
  }
  loadposts(group: string) {
    const win = this.data.postwindows[group];
    if (win?.loaded || win?.loadingolder) return Promise.resolve(false);
    return this.fetchposts(group, {}, "init");
  }
  loadolderposts(group: string) {
    const win = this.data.postwindows[group];
    if (!win || win.loadingolder || !win.hasolder || win.oldest === null) return Promise.resolve(false);
    return this.fetchposts(group, { before: win.oldest }, "older");
  }
  loadnewerposts(group: string) {
    const win = this.data.postwindows[group];
    if (!win || win.loadingnewer || !win.hasnewer || win.newest === null) return Promise.resolve(false);
    return this.fetchposts(group, { after: win.newest }, "newer");
  }
  change(payload: wire.Payload) {
    this.live?.batch.flush();
    const seq = this.data.seq;
    const next = wire.applyEvent(this.data, { seq: seq + 1, group_id: null, at, payload });
    this.publish((this.data = { ...next, seq }));
  }
  update(edit: (data: wire.Snapshot) => wire.Snapshot) {
    this.live?.batch.flush();
    this.publish((this.data = edit(this.data)));
  }
  async run<T>(label: string, live: (api: wire.WorkshopClient) => Promise<T>, demo: () => T, done: (value: T) => void) {
    try {
      const value = this.api ? await live(this.api) : demo();
      done(value);
      if (label) this.notify(label);
      return true;
    } catch (error) {
      this.notify(error instanceof Error ? error.message : String(error), true);
      return false;
    }
  }
  patch(group: wire.Group, status: wire.Groupstatus) {
    return this.updateGroup(group.id, { status }, "Group " + status);
  }
  "updateGroup"(id: string, body: wire.Grouppatch, label = "Group updated") {
    const group = this.data.groups.find((row) => row.id === id);
    const live = async (api: wire.WorkshopClient) => (await api.updateGroup(id, body)).group;
    return this.run(
      label,
      live,
      () => patchgroup(group, id, body),
      (data) => this.change({ type: "group_changed", data }),
    );
  }
  rebind(agent: wire.Agent, body: wire.Rebind = {}) {
    return this.run(
      agent.active_lease ? "Agent restarted" : "Agent started",
      async (api) => (await api.rebindAgent(agent.group_id, agent.id, body)).agent,
      () => hints.demorebind(agent, this.data.templates, body, this.id()),
      (data) => this.change({ type: "agent_changed", data }),
    );
  }
  tag(agent: wire.Agent, tags: string[]) {
    const clean = [...new Set(tags.map((item) => item.trim()).filter(Boolean))];
    const demo = (): wire.Agent => {
      if (clean.some((item) => item.startsWith("system:"))) throw new Error("system:* tags are read-only");
      return { ...agent, tags: [...systags(agent.tags), ...clean] };
    };
    return this.run(
      "Tags updated",
      async (api) => (await api.updateAgentTags(agent.group_id, agent.id, { tags: clean })).agent,
      demo,
      (data) => this.change({ type: "agent_changed", data }),
    );
  }
  stop(agent: wire.Agent, body?: { retire?: boolean; reason?: string }) {
    const clean = body?.reason?.trim() || undefined;
    const payload = body ? { ...body, reason: clean } : undefined;
    return this.run(
      body?.retire ? "Agent retired" : "Agent stopped",
      async (api) => (await api.stopAgent(agent.group_id, agent.id, payload)).agent,
      (): wire.Agent => ({
        ...agent,
        active_lease: null,
        turn_state: "cancelled",
        ...(body?.retire ? { retired_at: at, retire_reason: clean ?? null } : {}),
      }),
      (data) => this.change({ type: "agent_changed", data }),
    );
  }
  retire(agent: wire.Agent, reason?: string) {
    const clean = reason?.trim() || undefined;
    const demo = (): wire.Agent => ({
      ...agent,
      active_lease: null,
      turn_state: "cancelled",
      retired_at: at,
      retire_reason: clean ?? null,
    });
    return this.run(
      "Agent retired",
      async (api) => (await api.retireAgent(agent.group_id, agent.id, clean)).agent,
      demo,
      (data) => this.change({ type: "agent_changed", data }),
    );
  }
  steerturn(agent: wire.Agent, text: string) {
    const turn = openturn(this.data.turns, agent);
    if (!turn || !active(turn.state)) return undefined;
    this.change({ type: "turn_changed", data: pushsteer(turn, text, this.id()) });
    return turn;
  }
  prompt(agent: wire.Agent, text: string, steer: boolean) {
    const id = agent.active_lease;
    const steered = steer ? this.steerturn(agent, text) : undefined;
    const done = (result: Pick<wire.Agent, "turn_state">) => {
      if (!this.api && id && !steered) {
        const turn = hints.demoturn(this.id(), agent, id, text, steer, result.turn_state);
        this.change({ type: "turn_changed", data: turn });
      }
      if (this.data.agents.find((row) => row.id === agent.id) === agent) {
        this.change({ type: "agent_changed", data: { ...agent, turn_state: result.turn_state } });
      }
    };
    return this.run(
      "",
      (api) => api.promptAgent(agent.group_id, agent.id, { text, steer }),
      () => ({ accepted: true, turn_state: "streaming" }) as const,
      done,
    ).then((ok) => {
      if (!ok && steered) this.change({ type: "turn_changed", data: steered });
      return ok;
    });
  }
  ack(group: string, agent: string, seq: number) {
    const demo = (): wire.Cursor => ({ agent_id: agent, last_seq: seq, updated_at: at });
    const live = async (api: wire.WorkshopClient) => (await api.updateCursor(group, agent, { last_seq: seq })).cursor;
    return this.run("Cursor updated", live, demo, (data) => this.change({ type: "cursor_updated", data }));
  }
  saveblueprint(body: wire.Blueprint, editing?: wire.Template) {
    const provider = body.clear_provider
      ? null
      : body.provider_id === undefined
        ? (editing?.provider_id ?? null)
        : body.provider_id;
    const demo = (): wire.Template => ({
      id: editing?.id ?? this.id(),
      name: body.name,
      harness: body.harness,
      tier: body.tier ?? "standard",
      model: body.model,
      effort: body.effort ?? "medium",
      description: body.description ?? editing?.description ?? "",
      context: body.context ?? "",
      builtin: editing?.builtin ?? false,
      provider_id: provider,
      created_at: editing?.created_at ?? at,
      updated_at: at,
    });
    return this.run(
      editing ? "Template updated" : "Template created",
      async (api) =>
        editing ? (await api.patchTemplate(editing.id, body)).template : (await api.createTemplate(body)).template,
      demo,
      (data) => this.change({ type: "template_changed", data }),
    );
  }
  removeblueprint(template: wire.Template) {
    return this.run(
      "Template deleted",
      async (api) => {
        await api.deleteTemplate(template.id);
        return template.id;
      },
      () => template.id,
      (id) => this.change({ type: "template_deleted", data: { template_id: id } }),
    );
  }
  saveprovider(body: Partial<wire.Providerinput> & { name: string; "base_url": string }, editing?: wire.Provider) {
    const key = body.api_key?.trim() || "";
    const hint = key ? (key.startsWith("sk-") ? "sk-…" : "…") + key.slice(-4) : (editing?.api_key_hint ?? null);
    const demo = (): wire.Provider => ({
      id: editing?.id ?? this.id(),
      name: body.name,
      harness: body.harness ?? editing?.harness ?? "codex",
      base_url: body.base_url,
      wire_api: body.wire_api ?? editing?.wire_api ?? "responses",
      has_api_key: Boolean(key || editing?.has_api_key),
      api_key_hint: hint,
      created_at: editing?.created_at ?? at,
      updated_at: at,
    });
    const sync = (api: wire.WorkshopClient) =>
      editing ? api.patchProvider(editing.id, body) : api.createProvider(body as wire.Providerinput);
    return this.run(
      editing ? "Provider updated" : "Provider created",
      async (api) => (await sync(api)).provider,
      demo,
      (data) => this.change({ type: "provider_changed", data }),
    );
  }
  removeprovider(provider: wire.Provider) {
    const demo = () => {
      if (this.data.templates.some((row) => row.provider_id === provider.id)) {
        throw new Error("Provider is referenced by a template");
      }
      return provider.id;
    };
    return this.run(
      "Provider deleted",
      async (api) => {
        await api.deleteProvider(provider.id);
        return provider.id;
      },
      demo,
      (id) => this.change({ type: "provider_deleted", data: { provider_id: id } }),
    );
  }
  async testprovider(id: string, input: wire.Providerprobeinput = {}): Promise<wire.Providerprobe> {
    if (!this.api) return demoprobe(this.data.providers, id, input);
    return this.api.testProvider(id, input);
  }
  async probe() {
    if (!this.api) return demoharnesses(this.data);
    return (await this.api.listHarnesses()).harnesses;
  }
  async metrics(groupid?: string, window?: wire.Dashboardwindow) {
    if (!this.api) return { ...demodashboard(this.data, groupid), window };
    return (await this.api.getDashboard(groupid, window)).dashboard;
  }
  async quota(refresh = false): Promise<wire.Quotasnapshot> {
    if (!this.api) return demoquota();
    try {
      return (await (refresh ? this.api.refreshQuota() : this.api.getQuota())).quota;
    } catch {
      return { providers: [], refreshing: false };
    }
  }
  resolveinteraction(id: string, payload: Record<string, unknown>, note?: string) {
    return decide(this, id, ...resolution(id, payload, note));
  }
  escalateinteraction(id: string, note?: string) {
    return decide(this, id, ...escalation(id, note));
  }
  cancelinteraction(id: string) {
    return decide(this, id, ...cancellation(id));
  }
  upgrade(mode: Upgrademode = false) {
    const plan = upgradeplan(mode);
    const demo = () => ({ ...(this.data.daemon ?? demodaemon()), upgrade_state: plan.state, upgrade_error: null });
    return this.run(
      plan.label,
      async (api) => (await api.upgradeDaemon(plan.body)).daemon,
      demo,
      (data) => this.change({ type: "daemon_changed", data }),
    );
  }
  cancelupgrade() {
    const demo = () => ({ ...(this.data.daemon ?? demodaemon()), upgrade_state: "idle" as const, upgrade_error: null });
    return this.run(
      "Upgrade cancelled",
      async (api) => (await api.cancelUpgrade()).daemon,
      demo,
      (data) => this.change({ type: "daemon_changed", data }),
    );
  }
  "reorderGroups"(ids: string[]) {
    const previous = this.data.groups;
    this.publish((this.data = { ...this.data, groups: wire.reordergroups(this.data.groups, ids) }));
    const live = async (api: wire.WorkshopClient) => (await api.reorderGroups(ids)).groups;
    const done = (groups: wire.Group[]) => this.change({ type: "groups_reordered", data: { groups } });
    return this.run("Groups reordered", live, () => wire.reordergroups(previous, ids), done).then((ok) => {
      if (!ok) this.publish((this.data = { ...this.data, groups: previous }));
      return ok;
    });
  }
  "retireGroup"(group: wire.Group, reason?: string) {
    const clean = reason?.trim() || undefined;
    return this.run(
      "Group retired",
      async (api) => (await api.retireGroup(group.id, clean)).group,
      () => hints.demoretire(group, clean),
      (updated) => {
        this.change({ type: "group_changed", data: updated });
        for (const payload of hints.retireevents(this.data.agents, updated)) this.change(payload);
      },
    );
  }
  "updateGroupHint"(group: wire.Group, body: wire.Grouphint) {
    return this.run(
      hints.hintlabel(body),
      async (api) => (await api.updateGroupHint(group.id, body)).group,
      () => hints.demogrouphint(group, body),
      (data) => this.change({ type: "group_changed", data }),
    );
  }
  "updateHintConfig"(body: Partial<wire.Hintconfig>) {
    const base = this.data.hint ?? hints.demohint();
    return this.run(
      "Idle hint settings updated",
      async (api) => (await api.updateHintConfig(body)).hint,
      () => ({ ...base, ...body }),
      (data) => this.change({ type: "hint_config_changed", data }),
    );
  }
  async "updatePreferences"(patch: Partial<wire.Preferences>) {
    const seq = ++this.prefseq;
    const merged: wire.Preferences = { theme: "dark", ...this.data.preferences, ...patch };
    this.publish((this.data = { ...this.data, preferences: merged }));
    if (!this.api) return true;
    try {
      const result = await this.api.updatePreferences(patch);
      if (this.prefseq === seq)
        this.change({ type: "preferences_changed", data: { ...merged, ...result.preferences } });
      return true;
    } catch {
      return false;
    }
  }
  setsecretary(groupid: string | null, alert = this.data.secretary?.alert_on_decide ?? true) {
    const secretary = { group_id: groupid, alert_on_decide: alert };
    return this.run(
      "Secretary desk updated",
      async (api) => api.patchSecretaryConfig({ group_id: groupid, alert_on_decide: alert }),
      () => secretary,
      (data) => this.change({ type: "secretary_config_changed", data }),
    );
  }
  async radar(): Promise<wire.Secretaryradar> {
    if (this.api) return this.api.getSecretaryRadar();
    return {
      secretary_group_id: this.data.secretary?.group_id ?? null,
      groups: [],
      decisions: [],
      dispatches: [],
      alarms: [],
    };
  }
  inspectctx(surface: string, group?: wire.Group, agent?: wire.Agent) {
    const [groupid, grouptitle] = [group?.id ?? null, group?.title ?? null];
    const [sessionid, agentname] = [agent?.active_lease ?? null, agent?.name ?? null];
    return { surface, groupid, grouptitle, sessionid, agentname, route: globalThis.location?.hash || "#/" };
  }
  "sendFeedback"(anchor: wire.Feedbackanchor, comment: string, targetid?: string) {
    const clean = comment.trim();
    if (!clean) return Promise.resolve(false);
    const chosen = targetid ? this.data.agents.find((row) => row.id === targetid) : undefined;
    const demo = (): wire.Feedbackresult => ({
      task: { id: this.id() } as wire.Task,
      agent_id: chosen?.id ?? targetid ?? "forge",
      agent_name: chosen?.name ?? "forge",
      secretary_group_id: this.data.secretary?.group_id ?? "",
    });
    const body = targetid ? { anchor, comment: clean, target_agent_id: targetid } : { anchor, comment: clean };
    return this.run(
      "",
      (api) => api.sendFeedback(body),
      demo,
      (res) => this.notify(`已投递 @${res.agent_name || chosen?.name || "forge"}`),
    );
  }
  patchdispatch(id: string, body: Parameters<wire.WorkshopClient["patchDispatch"]>[1]) {
    const live = (api: wire.WorkshopClient) => api.patchDispatch(id, body);
    const demo = () => ({ id, ...body }) as wire.Dispatch;
    return this.run("Dispatch updated", live, demo, (data) => this.change({ type: "dispatch_changed", data }));
  }
  cancelwake(groupid: string, wakeid: string) {
    const live = (api: wire.WorkshopClient) => api.cancelWake(groupid, wakeid);
    const demo = () => ({ id: wakeid, group_id: groupid, status: "cancelled" }) as wire.Wakealarm;
    return this.run("Wake alarm cancelled", live, demo, (data) => this.change({ type: "wake_changed", data }));
  }
  async check() {
    if (!this.api) return this.data.daemon;
    const data = await this.api.getDaemon();
    this.change({ type: "daemon_changed", data });
    return data;
  }
}
export interface Panel {
  store: Store;
  detail: ReturnType<typeof view>;
}
export type Drill = { kind: "post"; id: string } | { kind: "turn"; id: string } | { kind: "material"; id: string };
