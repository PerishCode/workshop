<script lang="ts">
import type { Commandgroup } from "@workshop/client";
import { Card, Grid, Tag, Text } from "@workshop/components";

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
function seats() {
  const count = row.working_agents ?? 0;
  return count ? `${count} active` : "—";
}
function updated() {
  const stamp = row.last_activity_at ?? row.updated_at;
  if (!stamp) return "—";
  const age = Math.max(0, Date.now() - Date.parse(stamp));
  if (!Number.isFinite(age)) return "—";
  if (age < 60_000) return "just now";
  if (age < 3_600_000) return `${Math.floor(age / 60_000)}m ago`;
  if (age < 86_400_000) return `${Math.floor(age / 3_600_000)}h ago`;
  return `${Math.floor(age / 86_400_000)}d ago`;
}
function focus() {
  return "current_focus" in row ? row.current_focus : (row.latest_dispatch_summary ?? row.latest_dispatch?.summary);
}
function gate() {
  return (
    [
      row.pending_decisions ? `${row.pending_decisions} decision` : "",
      row.firing_alerts ? `${row.firing_alerts} alert` : "",
      row.next_timer_at ? `⏰ ${row.next_timer_at}` : "",
    ]
      .filter(Boolean)
      .join(" · ") || "—"
  );
}
function tone() {
  return { decision: "warn", alert: "danger", working: "ok", review: "accent", queued: "neutral", idle: "neutral" }[
    status()
  ];
}
</script>

<Card compact onclick={() => onclick?.(row.group_id ?? row.id ?? "")} label={row.title}>
  <Grid columns={7} gap="0.25rem"
    ><Text clamp title={row.title}>{row.title}{row.deputy_label ? ` · ${row.deputy_label}` : ""}</Text
    ><Text title={status()}>{status().replace(/^./, (value) => value.toUpperCase())}</Text
    ><Text clamp title={focus() ?? undefined}>{focus() ?? "—"}</Text
    ><Text kind={tasks() === "—" ? "muted" : "mono"}>{tasks()}</Text
    ><Text kind={seats() === "—" ? "muted" : "mono"}>{seats()}</Text
    ><Text kind={gate() === "—" ? "muted" : "mono"}>{gate()}</Text><Text kind="muted">{updated()}</Text></Grid
  >
</Card>
