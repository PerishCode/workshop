import * as proj from "./project";
import type * as prov from "./provider";
import type * as req from "./request";
import type * as mod from "./types";
export type { Detail } from "./request";
type Bound = { agent: mod.Agent; lease: mod.Lease };
class Failure extends Error {
  constructor(
    readonly status: number,
    readonly body: unknown,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
  }
}
const encode = encodeURIComponent;
const params = proj.params;
class Client {
  constructor(
    readonly base = "",
    private readonly token?: string,
    private readonly timeout?: number,
  ) {}
  private async request<T>(path: string, method = "GET", body?: unknown, abort?: AbortSignal): Promise<T> {
    const headers = new Headers({ Accept: "application/json" });
    if (body !== undefined) headers.set("Content-Type", "application/json");
    if (this.token) headers.set("Authorization", "Bearer " + this.token);
    const url = this.base.replace(/\/$/, "") + (path.startsWith("/") ? path : "/api/v1/" + path);
    const timed = method === "GET" && this.timeout ? AbortSignal.timeout(this.timeout) : undefined;
    const signal = abort && timed ? AbortSignal.any([abort, timed]) : (abort ?? timed);
    const response = await fetch(url, {
      credentials: "include",
      headers,
      method,
      body: JSON.stringify(body),
      signal,
    });
    const raw = await response.text();
    let value;
    try {
      value = raw ? JSON.parse(raw) : undefined;
    } catch {
      if (response.ok) throw new Failure(response.status, raw, "Invalid JSON response");
      value = raw;
    }
    if (!response.ok) {
      const message = value?.error?.message ?? value?.message ?? value?.error ?? value;
      throw new Failure(response.status, value, typeof message === "string" ? message : response.statusText);
    }
    return value;
  }
  "postTelemetry"(events: mod.Telemetryevent[]) {
    return this.request<{ accepted: number }>("telemetry", "POST", { events });
  }
  "getTelemetrySummary"(query: { window?: string; surface?: string; "group_id"?: string } = {}) {
    return this.request<mod.Telemetrysummary>(`telemetry/summary${params(query)}`);
  }
  health() {
    return this.request<mod.Daemonstatus>(`health`);
  }
  "getDaemon"() {
    return this.request<mod.Daemonstatus>(`daemon`);
  }
  "upgradeDaemon"(body: { force?: boolean; "when_idle"?: boolean; "timeout_secs"?: number } = {}) {
    return this.request<{ accepted: boolean; daemon: mod.Daemonstatus }>(`daemon/upgrade`, "POST", body);
  }
  "cancelUpgrade"() {
    return this.request<{ cancelled: boolean; daemon: mod.Daemonstatus }>(`daemon/upgrade`, "DELETE");
  }
  "listHarnesses"() {
    return this.request<{ harnesses: mod.Harnessinfo[] }>(`harnesses`);
  }
  "getDashboard"(id?: string, window?: mod.Dashboardwindow) {
    const query = [id ? `group_id=${encode(id)}` : "", window && window !== "all" ? `window=${encode(window)}` : ""]
      .filter(Boolean)
      .join("&");
    return this.request<{ dashboard: mod.Dashboard }>(`dashboard${query ? `?${query}` : ""}`);
  }
  "listChannels"() {
    return this.request<{ channels: prov.Channelrecord[] }>(`channels`);
  }
  "listChannelDrafts"(id: string, filter: { status?: mod.Draftstatus; limit?: number } = {}) {
    return this.request<{ drafts: mod.Channeldraft[] }>(`channels/${encode(id)}/drafts${params(filter)}`).then(
      (body) => body.drafts,
    );
  }
  "createChannelDraft"(id: string, body: prov.Draftinput) {
    return this.request<{ draft: mod.Channeldraft; merged?: boolean }>(`channels/${encode(id)}/drafts`, "POST", body);
  }
  "updateChannel"(id: string, body: prov.Channelpatch) {
    return this.request<{ channel: prov.Channelrecord }>(`channels/${encode(id)}`, "PATCH", body);
  }
  "listChannelThreads"(id: string, query: prov.Channelthreadsquery = {}) {
    return this.request<prov.Channelthreadspage>(`channels/${encode(id)}/threads${params(query)}`);
  }
  "getChannelThread"(id: string, chat: string, query: prov.Channelthreadquery = {}) {
    return this.request<prov.Channelthreadpage>(
      `channels/${encode(id)}/threads/${encode(chat)}${params({ include_ephemeral: false, ...query })}`,
    );
  }
  "setThreadTags"(id: string, chat: string, tags: string[]) {
    return this.request<{ "chat_id": string; tags: string[] }>(
      `channels/${encode(id)}/threads/${encode(chat)}/tags`,
      "PATCH",
      { tags },
    );
  }
  "updateThreadProfile"(id: string, chat: string, payload: proj.Chatprofilepatch) {
    const path = `channels/${encode(id)}/threads/${encode(chat)}/profile`;
    return this.request<{ "chat_id": string; "chat_profile": proj.Chatprofile }>(path, "PATCH", proj.chatbody(payload));
  }
  "upsertPerson"(payload: proj.Personupsert) {
    return this.request<proj.Personprofile>(
      `people/${encode(proj.personkey(payload))}`,
      "PUT",
      proj.personbody(payload),
    );
  }
  "listChannelIngress"(query: prov.Ingressquery = {}) {
    return this.request<{ events: prov.Ingressevent[] }>(`channels/ingress${params(query)}`);
  }
  "publishChannelDraft"(id: string, draft: string) {
    return this.request<{ draft: mod.Channeldraft }>(
      `channels/${encode(id)}/drafts/${encode(draft)}/publish`,
      "POST",
      {},
    ).then((body) => body.draft);
  }
  "discardChannelDraft"(id: string, draft: string, reason?: string) {
    return this.request<{ draft: mod.Channeldraft }>(`channels/${encode(id)}/drafts/${encode(draft)}/discard`, "POST", {
      reason,
    }).then((body) => body.draft);
  }
  "channelOverview"(window?: mod.Dashboardwindow) {
    return this.request<prov.Channeloverview>(`channels/overview${params({ window })}`);
  }
  "channelCircuit"(id: string) {
    return this.request<prov.Channelcircuit>(`channels/${encode(id)}/circuit`);
  }
  "updateChannelCircuit"(id: string, body: prov.Circuitpatch) {
    return this.request<prov.Channelcircuit>(`channels/${encode(id)}/circuit`, "PATCH", body);
  }
  "channelRules"(id: string) {
    return this.request<{ rules: prov.Channelrule[] }>(`channels/${encode(id)}/rules`);
  }
  "createChannelRule"(id: string, body: prov.Ruleinput) {
    return this.request<{ rule: prov.Channelrule }>(`channels/${encode(id)}/rules`, "POST", body);
  }
  "updateChannelRule"(id: string, rule: string, body: prov.Rulepatch) {
    return this.request<{ rule: prov.Channelrule }>(`channels/${encode(id)}/rules/${encode(rule)}`, "PATCH", body);
  }
  "deleteChannelRule"(id: string, rule: string) {
    return this.request<{ deleted: boolean; "rule_id": string }>(
      `channels/${encode(id)}/rules/${encode(rule)}`,
      "DELETE",
    );
  }
  "pauseChannel"(id: string) {
    return this.request<{ channel: prov.Channelrecord }>(`channels/${encode(id)}/pause`, "POST", {});
  }
  "resumeChannel"(id: string) {
    return this.request<{ channel: prov.Channelrecord }>(`channels/${encode(id)}/resume`, "POST", {});
  }
  "getQuota"() {
    return this.request<{ quota: mod.Quotasnapshot }>(`quota`);
  }
  "refreshQuota"() {
    return this.request<{ quota: mod.Quotasnapshot }>(`quota/refresh`, "POST");
  }
  "getQuotaSnapshots"(limit = 50) {
    return this.request<mod.Quotahistory>(`quota/snapshots?limit=${limit}`);
  }
  "progressTask"(id: string, task: string, body: mod.Taskprogress) {
    return this.request<{ task: mod.Task }>(`groups/${encode(id)}/tasks/${encode(task)}/progress`, "POST", body);
  }
  "listInteractions"(filter: { status?: string; target?: string; "group_id"?: string; limit?: number } = {}) {
    return this.request<{ interactions: mod.Interaction[] }>(`interactions${params(filter)}`).then(
      (body) => body.interactions,
    );
  }
  "getInteraction"(id: string) {
    return this.request<{ interaction: mod.Interaction }>(`interactions/${encode(id)}`).then(
      (body) => body.interaction,
    );
  }
  "resolveInteraction"(id: string, payload: Record<string, unknown>, note?: string) {
    return this.request<{ interaction: mod.Interaction }>(`interactions/${encode(id)}/resolve`, "POST", {
      payload,
      note,
    }).then((body) => body.interaction);
  }
  "escalateInteraction"(id: string, note?: string, patch?: Record<string, unknown>) {
    return this.request<{ interaction: mod.Interaction }>(`interactions/${encode(id)}/escalate`, "POST", {
      note,
      default_patch: patch,
    }).then((body) => body.interaction);
  }
  "cancelInteraction"(id: string) {
    return this.request<{ interaction: mod.Interaction }>(`interactions/${encode(id)}/cancel`, "POST", {}).then(
      (body) => body.interaction,
    );
  }
  "deferInteraction"(id: string, note?: string) {
    return this.request<mod.Deferresult>(
      `interactions/${encode(id)}/defer`,
      "POST",
      note !== undefined ? { note } : {},
    );
  }
  "listTemplates"() {
    return this.request<{ templates: mod.Template[] }>(`templates`);
  }
  "createTemplate"(body: req.Blueprint) {
    return this.request<{ template: mod.Template }>(`templates`, "POST", body);
  }
  "patchTemplate"(id: string, body: Partial<req.Blueprint>) {
    return this.request<{ template: mod.Template }>(`templates/${encode(id)}`, "PATCH", body);
  }
  "deleteTemplate"(id: string) {
    return this.request<{ deleted: boolean }>(`templates/${encode(id)}`, "DELETE");
  }
  "listProviders"() {
    return this.request<{ providers: prov.Provider[] }>(`providers`);
  }
  "createProvider"(body: prov.Providerinput) {
    return this.request<{ provider: prov.Provider }>(`providers`, "POST", body);
  }
  "patchProvider"(id: string, body: Partial<prov.Providerinput>) {
    return this.request<{ provider: prov.Provider }>(`providers/${encode(id)}`, "PATCH", body);
  }
  "deleteProvider"(id: string) {
    return this.request<{ deleted: boolean }>(`providers/${encode(id)}`, "DELETE");
  }
  "testProvider"(id: string, body: prov.Providerprobeinput = {}) {
    return this.request<prov.Providerprobe>(`providers/${encode(id)}/test`, "POST", body);
  }
  "listGroups"(status?: "active" | "retired" | "all", parentid?: string, label?: string) {
    return this.request<{ groups: mod.Group[] }>(`groups${params({ status, parent_id: parentid, label })}`);
  }
  "reorderGroups"(ids: string[]) {
    return this.request<{ groups: mod.Group[] }>(`groups/reorder`, "POST", { group_ids: ids });
  }
  "retireGroup"(id: string, reason?: string) {
    return this.request<mod.Retireresult>(`groups/${encode(id)}/retire`, "POST", reason ? { reason } : {});
  }
  "updateGroupHint"(id: string, body: mod.Grouphint) {
    return this.request<{ group: mod.Group }>(`groups/${encode(id)}/hint`, "POST", body);
  }
  "getPreferences"() {
    return this.request<{ preferences: mod.Preferences }>("preferences");
  }
  "updatePreferences"(patch: Partial<mod.Preferences>) {
    return this.request<{ preferences: mod.Preferences }>("preferences", "PATCH", patch);
  }
  "getHintConfig"() {
    return this.request<{ hint: mod.Hintconfig }>(`settings/hint`);
  }
  "updateHintConfig"(body: Partial<mod.Hintconfig>) {
    return this.request<{ hint: mod.Hintconfig }>(`settings/hint`, "PATCH", body);
  }
  "getSecretaryConfig"() {
    return this.request<{ secretary: req.Secretaryconfig }>(`settings/secretary`).then((result) => result.secretary);
  }
  "patchSecretaryConfig"(body: { "group_id"?: string | null; "alert_on_decide"?: boolean }) {
    return this.request<{ secretary: req.Secretaryconfig }>(`settings/secretary`, "PATCH", body).then(
      (result) => result.secretary,
    );
  }
  "getSecretaryRadar"() {
    return this.request<req.Secretaryradar>(`secretary/radar`);
  }
  "listInspections"(query: req.Inspectquery = {}) {
    return this.request<{ inspections: req.Groupinspection[] }>(`secretary/inspections${params(query)}`);
  }
  "triggerInspect"(body: req.Inspectinput) {
    return this.request<{ inspection: req.Groupinspection }>(`secretary/inspect`, "POST", body);
  }
  "sendFeedback"(input: req.Feedbackinput) {
    return this.request<req.Feedbackresult>(`secretary/feedback`, "POST", input);
  }
  "listDispatches"(query: { status?: req.Dispatchstatus; "target_group_id"?: string; limit?: number } = {}) {
    return this.request<{ dispatches: req.Dispatch[] }>(`secretary/dispatches${params(query)}`).then(
      (result) => result.dispatches,
    );
  }
  "createDispatch"(body: req.Dispatchinput) {
    return this.request<{ dispatch: req.Dispatch }>(`secretary/dispatches`, "POST", body).then(
      (result) => result.dispatch,
    );
  }
  "patchDispatch"(id: string, body: req.Dispatchpatch) {
    return this.request<{ dispatch: req.Dispatch }>(`secretary/dispatches/${encode(id)}`, "PATCH", body).then(
      (result) => result.dispatch,
    );
  }
  "listWakes"(groupid: string, status?: req.Wakestatus) {
    return this.request<{ alarms: req.Wakealarm[] }>(`groups/${encode(groupid)}/wakes${params({ status })}`).then(
      (result) => result.alarms,
    );
  }
  "createWake"(groupid: string, body: { "wake_at"?: string; "delay_secs"?: number; note: string }) {
    return this.request<{ alarm: req.Wakealarm }>(`groups/${encode(groupid)}/wakes`, "POST", body).then(
      (result) => result.alarm,
    );
  }
  "cancelWake"(groupid: string, wakeid: string) {
    return this.request<{ alarm: req.Wakealarm }>(`groups/${encode(groupid)}/wakes/${encode(wakeid)}`, "DELETE").then(
      (result) => result.alarm,
    );
  }
  "createGroup"(body: req.Creategroup) {
    return this.request<{ group: mod.Group; leader: mod.Agent; lease: mod.Lease }>(`groups`, "POST", body);
  }
  "getGroup"(id: string, opts?: req.Groupquery) {
    const query = params({
      turns_limit: opts?.turns_limit ?? opts?.turnsLimit,
      posts_limit: opts?.posts_limit ?? opts?.postsLimit,
    });
    return this.request<req.Detail>(`groups/${encode(id)}${query}`);
  }
  "getTurns"(id: string, opts?: req.Turnquery) {
    const query = params({
      agent_id: opts?.agent_id ?? opts?.agentId,
      before: opts?.before,
      after: opts?.after,
      limit: opts?.limit,
    });
    return this.request<mod.Turnpage>(`groups/${encode(id)}/turns${query}`, "GET", undefined, opts?.signal);
  }
  "getTurn"(id: string, turn: string) {
    return this.request<{ turn: mod.Turn }>(`groups/${encode(id)}/turns/${encode(turn)}`);
  }
  "getPosts"(id: string, opts?: req.Postquery) {
    const query = params({ before: opts?.before, after: opts?.after, limit: opts?.limit });
    return this.request<mod.Postpage>(`groups/${encode(id)}/posts${query}`, "GET", undefined, opts?.signal);
  }
  "getCharter"() {
    return this.request<{ charter: req.Charter }>("charter");
  }
  "patchCharter"(body: string) {
    return this.request<{ charter: req.Charter }>("charter", "PATCH", { body });
  }
  "getGroupPrompt"(id: string, role?: "leader" | "worker") {
    return this.request<req.Groupprompt>(`groups/${encode(id)}/prompt${params({ role })}`);
  }
  "patchGroup"(id: string, body: req.Grouppatch) {
    return this.updateGroup(id, body);
  }
  "updateGroup"(id: string, body: req.Grouppatch) {
    return this.request<{ group: mod.Group }>(`groups/${encode(id)}`, "PATCH", body);
  }
  "reportParent"(id: string, input: req.Groupreportinput) {
    return this.request<{ post: mod.Post; "parent_group_id": string; "woke_parent_leader": boolean }>(
      `groups/${encode(id)}/report`,
      "POST",
      input,
    );
  }
  "listAgents"(id: string, status?: "active" | "retired" | "all") {
    return this.request<{ agents: mod.Agent[] }>(`groups/${encode(id)}/agents${params({ status })}`);
  }
  "queryAgents"(id: string, opts: req.Agentquery = {}) {
    const query = params({ status: opts.status, q: opts.q, limit: opts.limit, before: opts.before });
    return this.request<req.Agentpage>(`groups/${encode(id)}/agents${query}`, "GET", undefined, opts.signal);
  }
  "pruneagents"(group: string, body: Record<string, unknown> = {}) {
    return this.request<Record<string, unknown>>(`groups/${encode(group)}/agents/prune`, "POST", body);
  }
  "spawnAgent"(id: string, body: req.Spawn) {
    return this.request<Bound>(`groups/${encode(id)}/agents`, "POST", body);
  }
  "updateAgentTags"(id: string, agent: string, body: { tags: string[] }) {
    return this.request<{ agent: mod.Agent }>(`groups/${encode(id)}/agents/${encode(agent)}/tags`, "PATCH", body);
  }
  "renameAgent"(id: string, agent: string, name: string) {
    return this.request<{ agent: mod.Agent }>(`groups/${encode(id)}/agents/${encode(agent)}`, "PATCH", { name });
  }
  "openLocal"(input: { path: string; line?: number; col?: number; reveal?: boolean }) {
    return this.request("local/open", "POST", input);
  }
  "promptAgent"(id: string, agent: string, body: { text: string; steer?: boolean }) {
    return this.request<{ accepted: true; "turn_state": mod.Turnstate }>(
      `groups/${encode(id)}/agents/${encode(agent)}/prompt`,
      "POST",
      body,
    );
  }
  "cancelAgent"(id: string, agent: string) {
    return this.request<{ cancelled: true }>(`groups/${encode(id)}/agents/${encode(agent)}/cancel`, "POST");
  }
  "rebindAgent"(id: string, agent: string, body: req.Rebind = {}) {
    return this.request<Bound>(`groups/${encode(id)}/agents/${encode(agent)}/rebind`, "POST", body);
  }
  "stopAgent"(id: string, agent: string, body?: { retire?: boolean; reason?: string }) {
    return this.request<{ stopped: true; agent: mod.Agent }>(
      `groups/${encode(id)}/agents/${encode(agent)}/stop`,
      "POST",
      body,
    );
  }
  "retireAgent"(id: string, agent: string, reason?: string) {
    const body = reason ? { reason } : {};
    return this.request<{ retired: true; agent: mod.Agent }>(
      `groups/${encode(id)}/agents/${encode(agent)}/retire`,
      "POST",
      body,
    );
  }
  "listPosts"(id: string, since = 0) {
    return this.request<{ posts: mod.Post[] }>(`groups/${encode(id)}/posts?since_seq=${since}`);
  }
  "createPost"(id: string, body: req.Message) {
    return this.request<{ post: mod.Post }>(`groups/${encode(id)}/posts`, "POST", body);
  }
  "updateCursor"(id: string, agent: string, body: { "last_seq": number }) {
    return this.request<{ cursor: mod.Cursor }>(`groups/${encode(id)}/agents/${encode(agent)}/cursor`, "POST", body);
  }
  "listMaterials"(id: string) {
    return this.request<{ materials: mod.Material[] }>(`groups/${encode(id)}/materials`);
  }
  "getMaterial"(id: string, interactionid?: string) {
    return this.request<{ material: mod.Material }>(
      `materials/${encode(id)}${params({ interaction_id: interactionid })}`,
    ).then((body) => body.material);
  }
  "createMaterial"(id: string, body: Pick<mod.Material, "name" | "kind" | "content"> & req.Author) {
    return this.request<{ material: mod.Material }>(`groups/${encode(id)}/materials`, "POST", body);
  }
  "listTasks"(id: string) {
    return this.request<{ tasks: mod.Task[] }>(`groups/${encode(id)}/tasks`);
  }
  "createTask"(id: string, body: req.Assignment) {
    return this.request<{ task: mod.Task }>(`groups/${encode(id)}/tasks`, "POST", body);
  }
  "transitionTask"(id: string, tid: string, body: req.Transition) {
    return this.request<{ task: mod.Task }>(`groups/${encode(id)}/tasks/${encode(tid)}/transition`, "POST", body);
  }
  "getProject"(id: string) {
    return this.request<proj.Projectbundle>(`groups/${encode(id)}/project`);
  }
  "updateProject"(id: string, body: proj.Projectpatch) {
    return this.request<{ project: proj.Project }>(`groups/${encode(id)}/project`, "PATCH", body);
  }
  "createItem"(id: string, body: proj.Createitem) {
    return this.request<{ item: proj.Item }>(`groups/${encode(id)}/items`, "POST", body);
  }
  "updateItem"(id: string, iid: string, body: proj.Patchitem) {
    return this.request<{ item: proj.Item }>(`groups/${encode(id)}/items/${encode(iid)}`, "PATCH", body);
  }
  "deleteItem"(id: string, iid: string) {
    return this.request<{ deleted: boolean; "item_id": string }>(`groups/${encode(id)}/items/${encode(iid)}`, "DELETE");
  }
  "verifyItem"(id: string, iid: string, body: proj.Verifyitem) {
    return this.request<{ item: proj.Item }>(`groups/${encode(id)}/items/${encode(iid)}/verify`, "POST", body);
  }
  "integrateItem"(id: string, iid: string, body: proj.Integrateitem) {
    return this.request<{ item: proj.Item; checkout: proj.Checkout | null }>(
      `groups/${encode(id)}/items/${encode(iid)}/integrate`,
      "POST",
      body,
    );
  }
  "openCheckout"(id: string, body: proj.Opencheckout = {}) {
    return this.request<{ checkout: proj.Checkout; item: proj.Item | null }>(
      `groups/${encode(id)}/checkouts`,
      "POST",
      body,
    );
  }
  "finishCheckout"(id: string, cid: string, body: proj.Finishcheckout = {}) {
    return this.request<{ checkout: proj.Checkout; report: mod.Finish }>(
      `groups/${encode(id)}/checkouts/${encode(cid)}/finish`,
      "POST",
      body,
    );
  }
  "workspaceDoctor"(body: { "repo_root": string }) {
    return this.request<{ doctor: mod.Doctor }>(`workspace/doctor`, "POST", body);
  }
  "workspaceCheck"(body: { "worktree_root": string }) {
    return this.request<{ checkout: mod.Workcheck }>(`workspace/check`, "POST", body);
  }
  "workspaceFinish"(body: { "worktree_root": string; "dry_run"?: boolean }) {
    return this.request<{ result: mod.Finish }>(`workspace/finish`, "POST", body);
  }
  "cleanupScan"(body: { root: string }) {
    return this.request<{ entries: mod.Inventory }>(`workspace/cleanup/scan`, "POST", body);
  }
  "cleanupPlan"(body: { root: string; targets: string[]; retained?: string[]; reason: string }) {
    return this.request<{ plan: mod.Plan }>(`workspace/cleanup/plan`, "POST", body);
  }
  "cleanupApply"(body: { "plan_id": string }) {
    return this.request<{ report: mod.Report }>(`workspace/cleanup/apply`, "POST", body);
  }
  "cleanupRetire"(body: { "plan_id": string }) {
    return this.request<{ retired: boolean }>(`workspace/cleanup/retire`, "POST", body);
  }
}
export { Client as WorkshopClient, Failure as ApiError };
