import { render } from "svelte/server";
import { expect, it, vi } from "vitest";
import Overview from "@/dashboard/Overview.svelte";
import { demodashboard, fixture } from "@/lib/fixture";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

it("renders alert summary, deputy triage, and active firing alerts", () => {
  const data = fixture();
  const alert = {
    id: "alert-1",
    severity: "high",
    kind: "stall",
    summary: "Turn needs attention",
    occurrences: 3,
    group_id: "release",
    group_title: "Release readiness",
    routed_agent_id: "ada",
    routed_agent_name: "Deputy Ada",
  };
  const dashboard = {
    ...demodashboard(data),
    command: {
      alerts: {
        firing_total: 2,
        firing_high: 1,
        firing_warn: 1,
        resolved_window: 4,
        suppressed_occurrences_window: 3,
        by_deputy: [{ agent_id: "ada", agent_name: "Deputy Ada", firing_total: 2, firing_high: 1, resolved_window: 2 }],
        recent_firing: [alert],
      },
    },
  };
  const body = render(Overview, {
    props: { data, dashboard, openagent: vi.fn(), opengroup: vi.fn(), opentab: vi.fn() },
  }).body;
  for (const label of [
    "Firing (High / Warn)",
    "Suppressed / Deduped",
    "Resolved (window)",
    "Deputy Ada",
    "Turn needs attention",
    "3 occurrences",
  ])
    expect(body).toContain(label);
});

it("renders calm zero-firing state and legacy friction fallback", () => {
  const data = fixture();
  const dashboard = { ...demodashboard(data), fleet: { ...demodashboard(data).fleet, inbox_timeouts: 2 } };
  const body = render(Overview, { props: { data, dashboard } }).body;
  expect(body).toContain("All clear · 0 firing alerts");
  expect(body).toContain("2 inbox timeouts");
  expect(body).not.toContain("Groups");
  expect(body).not.toContain("Runtime Agents");
  expect(body).not.toContain("Turns Ledger");
  expect(body).not.toContain("Usagekpi");
});

it("renders compact workstreams views and command workstreams", () => {
  const data = fixture();
  const workstream = {
    group_id: "release",
    title: "Release readiness",
    latest_dispatch_summary: "Stale summary",
    current_focus: null,
    active_open_tasks: 3,
    working_agents: 2,
    blocked_tasks: 1,
    firing_alerts: 1,
    awaiting_review_tasks: 2,
  };
  const dashboard = {
    ...demodashboard(data),
    command: { initiatives: { pending_interactions: 2, active_groups: [workstream] } },
  };
  const body = render(Overview, { props: { data, dashboard, opengroup: vi.fn(), opentab: vi.fn() } }).body;
  for (const label of [
    "Workstreams",
    "Active",
    "By Domain",
    "Decisions",
    "Queued &amp; Timers",
    "Release readiness",
    "Alert",
    "—",
    "3 / 2",
    "2 active",
  ])
    expect(body).toContain(label);
});

it("falls back to snapshot interactions and active groups without command data", () => {
  const data = { ...fixture(), interactions: [{ ...fixture().interactions[0], status: "pending" as const }] };
  const body = render(Overview, { props: { data, dashboard: demodashboard(data) } }).body;
  expect(body).toContain("Workstreams");
  expect(body).toContain("Decisions");
  expect(body).toContain(data.groups.find((row) => row.status === "active")?.title ?? "");
});

it("keeps the workstreams collapse preference and removes the desk footer", () => {
  const source = readFileSync(
    fileURLToPath(new URL("../../src/dashboard/Initiatives.svelte", import.meta.url)),
    "utf8",
  );
  const overview = readFileSync(fileURLToPath(new URL("../../src/dashboard/Overview.svelte", import.meta.url)), "utf8");
  expect(source).toContain("workshop.dashboard.workstreams.collapsed");
  expect(
    readFileSync(fileURLToPath(new URL("../../src/dashboard/sub/Idle.svelte", import.meta.url)), "utf8"),
  ).toContain("+${count} idle");
  expect(overview).not.toContain("Secretarydesk");
});

it("keeps domain rows expanded by default and renders status tags", () => {
  const domains = readFileSync(
    fileURLToPath(new URL("../../src/dashboard/sub/Domains.svelte", import.meta.url)),
    "utf8",
  );
  const row = readFileSync(fileURLToPath(new URL("../../src/dashboard/sub/Row.svelte", import.meta.url)), "utf8");
  expect(domains).toContain("let collapsed = $state<Record<string, boolean>>({});");
  expect(domains).toContain("{#if !collapsed[name]}");
  expect(row).toContain("<Tag tone={tone()}>");
});
