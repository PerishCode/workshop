<script lang="ts">
import type { Commandgroup } from "@workshop/client";
import { Grid, Row as BaseRow, Tag, Text } from "@workshop/components";
import { clock } from "../../lib/format";
let { row, onclick }: { row: Commandgroup; onclick?: (id: string) => void } = $props();
function status() {
  if ((row.pending_decisions ?? 0) > 0) return "decision";
  if ((row.firing_alerts ?? 0) > 0) return "alert";
  if ((row.working_agents ?? 0) > 0) return "working";
  if ((row.awaiting_review_tasks ?? 0) > 0) return "review";
  if ((row.queued_dispatches ?? 0) > 0) return "queued";
  return row.status ?? "idle";
}
function tasks() {
  const open = row.active_open_tasks ?? 0;
  const review = row.awaiting_review_tasks ?? 0;
  return open || review ? `${open} / ${review}` : "—";
}
function updated() {
  const stamp = row.last_activity_at ?? row.updated_at;
  if (!stamp) return "—";
  const age = Math.max(0, Date.now() - Date.parse(stamp));
  if (!Number.isFinite(age)) return "—";
  if (age < 60000) return "just now";
  if (age < 3600000) return `${Math.floor(age / 60000)}m ago`;
  if (age < 86400000) return `${Math.floor(age / 3600000)}h ago`;
  return `${Math.floor(age / 86400000)}d ago`;
}
function focus() {
  return "current_focus" in row ? row.current_focus : (row.latest_dispatch_summary ?? row.latest_dispatch?.summary);
}
function tone(): "warn" | "danger" | "ok" | "accent" | "neutral" {
  return { decision: "warn", alert: "danger", working: "ok", review: "accent", queued: "neutral", idle: "neutral" }[
    status()
  ] as "warn" | "danger" | "ok" | "accent" | "neutral";
}
function gate() {
  return (
    [
      row.pending_decisions ? `${row.pending_decisions} decision` : "",
      row.firing_alerts ? `${row.firing_alerts} alert` : "",
      row.next_timer_at ? `⏰ ${clock(row.next_timer_at)}` : "",
    ]
      .filter(Boolean)
      .join(" · ") || "—"
  );
}
</script>
<BaseRow onclick={() => onclick?.(row.group_id ?? row.id ?? "")}>
  <Grid template="minmax(170px, 1.35fr) 96px minmax(220px, 2.3fr) 74px 86px 124px 76px" gap="0.25rem"
    ><Text clamp title={row.title}>{row.title}{row.deputy_label ? ` · ${row.deputy_label}` : ""}</Text
    ><Tag tone={tone()}>{status().replace(/^./, (value) => value.toUpperCase())}</Tag
    ><Text clamp title={focus() ?? undefined}>{focus() ?? "—"}</Text
    ><Text kind={tasks() === "—" ? "muted" : "mono"}>{tasks()}</Text>{#if row.working_agents}
      <Tag tone="ok" dot>{row.working_agents} active</Tag>
    {:else}
      <Text kind="muted">—</Text>
    {/if}<Text kind={gate() === "—" ? "muted" : "mono"}>{gate()}</Text><Text kind="muted">{updated()}</Text></Grid
  >
</BaseRow>
