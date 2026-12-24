use crate::{App, Clock, EventPayload};
use workshop_core::{IngressEvent, IngressStatus};

pub(crate) fn should_ack_onit(
    channel: &workshop_core::Channel,
    routes: &[workshop_core::ChannelRoute],
) -> bool {
    channel.allows_ack_onit()
        && routes.iter().any(|route| {
            route.allow_wake
                && route.feed_mode == workshop_core::FeedMode::PostAndWake
                && route.ack_onit
        })
}

pub(crate) async fn pure_ack(app: &App, event: &IngressEvent) -> crate::Api<Option<&'static str>> {
    let since = (Clock::now_utc() - time::Duration::hours(24))
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let db = app.db.lock().await;
    let recent = db.has_recent_channel_outbound(event.channel_id, &event.chat_id, &since)?;
    let pending = db.has_pending_channel_intake(event.channel_id, &event.chat_id)?;
    Ok(workshop_channel::admission::pure_ack(
        event, recent, pending,
    ))
}

pub(crate) async fn suppress(app: &App, event: &mut IngressEvent) -> crate::Api<bool> {
    let Some(rule) = pure_ack(app, event).await? else {
        return Ok(false);
    };
    event.status = IngressStatus::Handled0Token;
    event.disposition_reason = Some("pure_ack_0token".into());
    let db = app.db.lock().await;
    db.update_ingress(event)?;
    app.emit(&db, None, EventPayload::ChannelIngress(event.clone()))?;
    crate::bridge::log::log_line(
        "channel",
        &format!(
            "channel_ingress_pure_ack_suppressed channel_id={} ingress_id={} matched_rule={rule}",
            event.channel_id, event.id
        ),
    );
    Ok(true)
}
