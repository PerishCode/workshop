use crate::{Result, Store, many};
use std::collections::{HashMap, HashSet};
use time::OffsetDateTime;
use workshop_core::*;

impl Store {
    pub fn channel_overview(
        &self,
        window: ChannelMetricsWindow,
    ) -> Result<(ChannelOverviewSummary, Vec<ChannelMetrics>)> {
        let cutoff = window.cutoff(OffsetDateTime::now_utc());
        let channels = self.list_channels()?;
        let ingress = self.list_ingress(None, None, u32::MAX)?;
        let deliveries = self.list_channel_deliveries_including_ephemeral(None)?;
        let turns = self.list_turns(None)?;
        let posts: Vec<Post> = many(&self.0, "SELECT data FROM posts", [])?;
        let dispatches: Vec<Dispatch> = many(&self.0, "SELECT data FROM dispatches", [])?;
        let post_keys: HashMap<PostId, (GroupId, i64)> = posts
            .iter()
            .map(|post| (post.id, (post.group_id, post.seq)))
            .collect();
        let mut result = Vec::with_capacity(channels.len());
        let mut summary = ChannelOverviewSummary {
            total_channels: channels.len() as u64,
            ..Default::default()
        };
        for channel in channels {
            let in_window = |at: time::OffsetDateTime| cutoff.is_none_or(|start| at >= start);
            let events: Vec<_> = ingress
                .iter()
                .filter(|v| v.channel_id == channel.id && in_window(v.created_at))
                .collect();
            let mut funnel = ChannelFunnelMetrics::default();
            funnel.ingress_total = events.len() as u64;
            for event in &events {
                add_funnel_status(&mut funnel, event.status);
            }
            let mut delivery = ChannelDeliveryMetrics::default();
            for item in deliveries
                .iter()
                .filter(|v| v.channel_id == channel.id && in_window(v.created_at))
            {
                add_delivery_status(&mut delivery, item.status, item.delivery_kind);
            }
            let mut attribution = ChannelAttributionMetrics::default();
            let refs = attribution_refs(
                &channel.id,
                &events,
                &posts,
                &dispatches,
                &post_keys,
                cutoff,
            );
            let mut matched = HashSet::new();
            for turn in turns.iter().filter(|v| turn_attributed(v, cutoff, &refs)) {
                let new_turn = matched.insert(turn.id);
                let _ = new_turn.then(|| add_attribution(&mut attribution, turn));
            }
            let connected = channel.status == ChannelStatus::Connected;
            summary.connected_channels += connected as u64;
            summary.degraded_channels += (channel.status == ChannelStatus::Degraded) as u64;
            summary.paused_channels += (channel.status == ChannelStatus::Paused) as u64;
            summary.ingress_total += funnel.ingress_total;
            summary.handled_zero_token += funnel.handled_zero_token;
            summary.breaker_blocked += funnel.breaker_blocked;
            summary.quota_shed += funnel.quota_shed;
            summary.quarantined += funnel.quarantined;
            summary.alert_folded += funnel.alert_folded;
            summary.woke_turns += funnel.woke_turns;
            summary.admitted += funnel.admitted;
            summary.filtered += funnel.filtered;
            summary.dropped += funnel.dropped;
            summary.deliveries_applied += delivery.applied;
            summary.deliveries_pending += delivery.pending;
            summary.deliveries_failed += delivery.failed;
            summary.deliveries_unknown += delivery.unknown;
            summary.message_deliveries_applied += delivery.message_applied;
            summary.message_deliveries_pending += delivery.message_pending;
            summary.message_deliveries_failed += delivery.message_failed;
            summary.message_deliveries_unknown += delivery.message_unknown;
            summary.ephemeral_deliveries_applied += delivery.ephemeral_applied;
            summary.ephemeral_deliveries_failed += delivery.ephemeral_failed;
            summary.attributed_tokens += attribution.total_tokens;
            summary.attributed_billable_tokens += attribution.billable_tokens;
            summary.attributed_turns += attribution.turns;
            let breaker = self.channel_breaker_or_default(channel.id)?;
            result.push(ChannelMetrics {
                id: channel.id,
                name: channel.name,
                kind: channel.kind,
                status: format_status(channel.status),
                connected,
                last_error: channel.last_error,
                circuit_mode: breaker.mode,
                quota_floor_pct: breaker.quota_floor_pct.round().clamp(0.0, 100.0) as u8,
                funnel,
                deliveries: delivery,
                attribution,
            });
        }
        Ok((summary, result))
    }
}

fn add_funnel_status(metrics: &mut ChannelFunnelMetrics, status: IngressStatus) {
    match status {
        IngressStatus::Handled0Token => metrics.handled_zero_token += 1,
        IngressStatus::CircuitBlocked => metrics.breaker_blocked += 1,
        IngressStatus::QuotaShed => metrics.quota_shed += 1,
        IngressStatus::Quarantined => metrics.quarantined += 1,
        IngressStatus::AlertFolded => metrics.alert_folded += 1,
        IngressStatus::Woke => {
            metrics.woke_turns += 1;
            metrics.admitted += 1;
        }
        _ => {}
    }
    metrics.filtered = metrics.quarantined + metrics.handled_zero_token + metrics.alert_folded;
    metrics.dropped = metrics.quota_shed + metrics.breaker_blocked;
}

fn add_delivery_status(
    metrics: &mut ChannelDeliveryMetrics,
    status: DeliveryStatus,
    kind: DeliveryKind,
) {
    match status {
        DeliveryStatus::Applied => metrics.applied += 1,
        DeliveryStatus::Pending => metrics.pending += 1,
        DeliveryStatus::FailedTerminal => metrics.failed += 1,
        DeliveryStatus::Unknown => metrics.unknown += 1,
        DeliveryStatus::Cancelled => {}
    }
    match (kind, status) {
        (DeliveryKind::Message, DeliveryStatus::Applied) => metrics.message_applied += 1,
        (DeliveryKind::Message, DeliveryStatus::Pending) => metrics.message_pending += 1,
        (DeliveryKind::Message, DeliveryStatus::FailedTerminal) => metrics.message_failed += 1,
        (DeliveryKind::Message, DeliveryStatus::Unknown) => metrics.message_unknown += 1,
        (DeliveryKind::EphemeralStatus, DeliveryStatus::Applied) => metrics.ephemeral_applied += 1,
        (DeliveryKind::EphemeralStatus, DeliveryStatus::FailedTerminal) => {
            metrics.ephemeral_failed += 1
        }
        _ => {}
    }
}

struct AttributionRefs {
    board: HashSet<(GroupId, i64)>,
    global: HashSet<String>,
}

fn turn_attributed(
    turn: &Turn,
    cutoff: Option<time::OffsetDateTime>,
    refs: &AttributionRefs,
) -> bool {
    cutoff.is_none_or(|start| turn.started_at >= start)
        && turn.source_ref.as_ref().is_some_and(|source| {
            board_matches(source, turn.group_id, &refs.board)
                || global_matches(source, &refs.global)
        })
}

fn board_matches(source: &str, group: GroupId, refs: &HashSet<(GroupId, i64)>) -> bool {
    source
        .strip_prefix("board:")
        .and_then(|seq| seq.parse().ok())
        .is_some_and(|seq| refs.contains(&(group, seq)))
}

fn global_matches(source: &str, refs: &HashSet<String>) -> bool {
    refs.iter().any(|reference| source.contains(reference))
}

fn add_attribution(metrics: &mut ChannelAttributionMetrics, turn: &Turn) {
    metrics.turns += 1;
    metrics.input_tokens += turn.usage.input;
    metrics.cached_tokens += turn.usage.cached;
    metrics.output_tokens += turn.usage.output;
    metrics.total_tokens += turn.usage.total;
    metrics.billable_tokens += turn
        .usage
        .input
        .saturating_sub(turn.usage.cached)
        .saturating_add(turn.usage.output);
}

fn attribution_refs(
    channel: &ChannelId,
    events: &[&IngressEvent],
    posts: &[Post],
    dispatches: &[Dispatch],
    post_keys: &HashMap<PostId, (GroupId, i64)>,
    cutoff: Option<time::OffsetDateTime>,
) -> AttributionRefs {
    let ids: HashSet<String> = events.iter().map(|event| event.id.to_string()).collect();
    let mut refs = AttributionRefs {
        board: HashSet::new(),
        global: HashSet::new(),
    };
    for event in events {
        refs.global.insert(event.id.to_string());
        refs.global.insert(event.channel_id.to_string());
    }
    for post in posts.iter().filter(|post| {
        post.system_event.as_deref() == Some("channel_ingress")
            && post.body.contains(&format!("channel_id=\"{channel}\""))
            && (ids
                .iter()
                .any(|id| post.body.contains(&format!("ingress_id=\"{id}\"")))
                || cutoff.is_none_or(|start| post.created_at >= start))
    }) {
        if let Some(&(group, seq)) = post_keys.get(&post.id) {
            refs.board.insert((group, seq));
        }
    }
    for dispatch in dispatches.iter().filter(|dispatch| {
        dispatch
            .source_ingress_id
            .is_some_and(|id| ids.contains(&id.to_string()))
    }) {
        if let Some(post_id) = dispatch.delivered_post_id {
            if let Some(&(group, seq)) = post_keys.get(&post_id) {
                refs.board.insert((group, seq));
            }
        }
        if let Some(task) = dispatch.direct_task_id {
            refs.global.insert(format!("task:{task}"));
        }
        refs.global.insert(format!("dispatch:{}", dispatch.id));
    }
    refs
}

fn format_status(value: ChannelStatus) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(test)]
mod tests;
