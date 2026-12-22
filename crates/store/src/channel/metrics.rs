use crate::{Result, Store};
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
        let deliveries = self.list_channel_deliveries(None)?;
        let turns = self.list_turns(None)?;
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
                add_delivery_status(&mut delivery, item.status);
            }
            let mut attribution = ChannelAttributionMetrics::default();
            let refs: Vec<String> = events
                .iter()
                .flat_map(|v| [v.id.to_string(), v.channel_id.to_string()])
                .collect();
            for turn in turns.iter().filter(|v| attributed(v, cutoff, &refs)) {
                attribution.turns += 1;
                attribution.input_tokens += turn.usage.input;
                attribution.output_tokens += turn.usage.output;
                attribution.total_tokens += turn.usage.total;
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
            summary.deliveries_applied += delivery.applied;
            summary.deliveries_pending += delivery.pending;
            summary.deliveries_failed += delivery.failed;
            summary.deliveries_unknown += delivery.unknown;
            summary.attributed_tokens += attribution.total_tokens;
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

fn attributed(turn: &Turn, cutoff: Option<time::OffsetDateTime>, refs: &[String]) -> bool {
    cutoff.is_none_or(|start| turn.started_at >= start)
        && turn
            .source_ref
            .as_ref()
            .is_some_and(|value| refs.iter().any(|id| value.contains(id)))
}

fn add_funnel_status(metrics: &mut ChannelFunnelMetrics, status: IngressStatus) {
    match status {
        IngressStatus::Handled0Token => metrics.handled_zero_token += 1,
        IngressStatus::CircuitBlocked => metrics.breaker_blocked += 1,
        IngressStatus::QuotaShed => metrics.quota_shed += 1,
        IngressStatus::Quarantined => metrics.quarantined += 1,
        IngressStatus::AlertFolded => metrics.alert_folded += 1,
        IngressStatus::Woke => metrics.woke_turns += 1,
        _ => {}
    }
}

fn add_delivery_status(metrics: &mut ChannelDeliveryMetrics, status: DeliveryStatus) {
    match status {
        DeliveryStatus::Applied => metrics.applied += 1,
        DeliveryStatus::Pending => metrics.pending += 1,
        DeliveryStatus::FailedTerminal => metrics.failed += 1,
        DeliveryStatus::Unknown => metrics.unknown += 1,
        DeliveryStatus::Cancelled => {}
    }
}

fn format_status(value: ChannelStatus) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".into())
}
