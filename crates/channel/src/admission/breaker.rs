use std::collections::{HashMap, VecDeque};
use time::{Duration, OffsetDateTime};
use workshop_core::{
    AdmissionCounts, BreakerConfig, ChannelId, CircuitMode, CircuitState, CircuitStatus,
    IngressEvent, QuotaSnapshot,
};

pub fn min_quota_pct(snapshot: &QuotaSnapshot) -> Option<f64> {
    let mut min: Option<f64> = None;
    for provider in &snapshot.providers {
        if provider.status != "ok" && provider.status != "stale" {
            continue;
        }
        for bucket in &provider.buckets {
            if !bucket.remaining_pct.is_finite() {
                continue;
            }
            min = Some(match min {
                Some(current) => current.min(bucket.remaining_pct),
                None => bucket.remaining_pct,
            });
        }
    }
    min
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuotaMinimum {
    pub remaining_pct: f64,
    pub pool: Option<String>,
}

fn quota_reason(minimum: &QuotaMinimum, floor: f64) -> String {
    let pool = minimum
        .pool
        .as_deref()
        .map(|pool| format!(" ({pool})"))
        .unwrap_or_default();
    format!(
        "provider quota{} {:.1}% below floor {:.1}%",
        pool, minimum.remaining_pct, floor
    )
}

fn prune(window: &mut VecDeque<OffsetDateTime>, window_secs: u64, now: OffsetDateTime) {
    if window_secs == 0 {
        window.clear();
        return;
    }
    let cutoff = now - Duration::seconds(window_secs as i64);
    while let Some(front) = window.front() {
        if *front <= cutoff {
            window.pop_front();
        } else {
            break;
        }
    }
}

fn exceeded(window: &VecDeque<OffsetDateTime>, limit: u32, window_secs: u64) -> bool {
    limit > 0 && window_secs > 0 && window.len() >= limit as usize
}

#[derive(Clone, Debug)]
struct ChannelTrip {
    reason: String,
    cooldown_until: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BreakerOutcome {
    Allowed,
    CircuitBlocked {
        reason: String,
        cooldown_until: Option<OffsetDateTime>,
    },
    QuotaShed {
        reason: String,
        quota_min_pct: f64,
    },
}

#[derive(Default)]
pub struct BreakerState {
    per_sender: HashMap<(ChannelId, String), VecDeque<OffsetDateTime>>,
    per_chat: HashMap<(ChannelId, String), VecDeque<OffsetDateTime>>,
    per_channel: HashMap<ChannelId, VecDeque<OffsetDateTime>>,
    global: VecDeque<OffsetDateTime>,
    trips: HashMap<ChannelId, ChannelTrip>,
    notice_sent: HashMap<(&'static str, ChannelId, String), OffsetDateTime>,
}

impl BreakerState {
    pub fn allow_notice(
        &mut self,
        kind: &'static str,
        channel_id: ChannelId,
        chat_id: &str,
        cooldown_secs: u64,
        now: OffsetDateTime,
    ) -> bool {
        if cooldown_secs == 0 {
            return true;
        }
        let key = (kind, channel_id, chat_id.to_string());
        let span = Duration::seconds(cooldown_secs as i64);
        if let Some(prev) = self.notice_sent.get(&key) {
            if now < *prev + span {
                return false;
            }
        }
        self.notice_sent.insert(key, now);
        true
    }

    pub fn reset_channel(&mut self, channel_id: ChannelId) {
        self.trips.remove(&channel_id);
    }

    pub fn check_and_record(
        &mut self,
        event: &IngressEvent,
        config: &BreakerConfig,
        quota_minimum: Option<&QuotaMinimum>,
        now: OffsetDateTime,
    ) -> BreakerOutcome {
        if config.mode == CircuitMode::Open {
            return BreakerOutcome::CircuitBlocked {
                reason: "manual circuit open".into(),
                cooldown_until: None,
            };
        }
        if config.mode != CircuitMode::Closed {
            if let Some(outcome) = self.check_quota(config, quota_minimum) {
                return outcome;
            }
            if let Some(outcome) = self.check_active_trip(config.channel_id, now) {
                return outcome;
            }
            if let Some(outcome) = self.check_windows(event, config, now) {
                return outcome;
            }
        }
        self.record_wake(event, config, now);
        BreakerOutcome::Allowed
    }

    pub fn status(
        &self,
        config: &BreakerConfig,
        counts: AdmissionCounts,
        quota_minimum: Option<&QuotaMinimum>,
        now: OffsetDateTime,
    ) -> CircuitStatus {
        let (state, reason, cooldown_until) = self.effective_state(config, quota_minimum, now);
        CircuitStatus {
            channel_id: config.channel_id,
            mode: config.mode,
            state,
            reason,
            cooldown_until,
            handled_0token_today: counts.handled_0token,
            blocked_today: counts.blocked,
            wakes_today: counts.wakes,
            quota_min_pct: quota_minimum.map(|minimum| minimum.remaining_pct),
        }
    }

    fn effective_state(
        &self,
        config: &BreakerConfig,
        quota_minimum: Option<&QuotaMinimum>,
        now: OffsetDateTime,
    ) -> (CircuitState, Option<String>, Option<OffsetDateTime>) {
        if config.mode == CircuitMode::Open {
            return (CircuitState::Open, Some("manual circuit open".into()), None);
        }
        if config.mode == CircuitMode::Closed {
            return (CircuitState::Closed, None, None);
        }
        if let Some(minimum) = quota_minimum
            && let min_pct = minimum.remaining_pct
            && config.quota_floor_pct > 0.0
            && min_pct < config.quota_floor_pct
        {
            let reason = quota_reason(minimum, config.quota_floor_pct);
            return (CircuitState::QuotaShed, Some(reason), None);
        }
        if let Some(trip) = self.trips.get(&config.channel_id)
            && now < trip.cooldown_until
        {
            return (
                CircuitState::Open,
                Some(trip.reason.clone()),
                Some(trip.cooldown_until),
            );
        }
        (CircuitState::Closed, None, None)
    }

    fn check_quota(
        &self,
        config: &BreakerConfig,
        quota_minimum: Option<&QuotaMinimum>,
    ) -> Option<BreakerOutcome> {
        let minimum = quota_minimum?;
        let min_pct = minimum.remaining_pct;
        if config.quota_floor_pct <= 0.0 || min_pct >= config.quota_floor_pct {
            return None;
        }
        Some(BreakerOutcome::QuotaShed {
            reason: quota_reason(minimum, config.quota_floor_pct),
            quota_min_pct: min_pct,
        })
    }

    fn check_active_trip(
        &mut self,
        channel_id: ChannelId,
        now: OffsetDateTime,
    ) -> Option<BreakerOutcome> {
        let trip = self.trips.get(&channel_id)?;
        if now < trip.cooldown_until {
            return Some(BreakerOutcome::CircuitBlocked {
                reason: trip.reason.clone(),
                cooldown_until: Some(trip.cooldown_until),
            });
        }
        self.trips.remove(&channel_id);
        None
    }

    fn check_windows(
        &mut self,
        event: &IngressEvent,
        config: &BreakerConfig,
        now: OffsetDateTime,
    ) -> Option<BreakerOutcome> {
        let sender_key = (event.channel_id, event.sender_id.clone());
        let sender_win = self.per_sender.entry(sender_key).or_default();
        prune(sender_win, config.per_sender_window_secs, now);
        if exceeded(
            sender_win,
            config.per_sender_limit,
            config.per_sender_window_secs,
        ) {
            let reason = format!(
                "per_sender limit {}/{}s exceeded",
                config.per_sender_limit, config.per_sender_window_secs
            );
            return Some(self.trip(config, reason, now));
        }

        let chat_key = (event.channel_id, event.chat_id.clone());
        let chat_win = self.per_chat.entry(chat_key).or_default();
        prune(chat_win, config.per_chat_window_secs, now);
        if exceeded(chat_win, config.per_chat_limit, config.per_chat_window_secs) {
            let reason = format!(
                "per_chat limit {}/{}s exceeded",
                config.per_chat_limit, config.per_chat_window_secs
            );
            return Some(self.trip(config, reason, now));
        }

        let chan_win = self.per_channel.entry(event.channel_id).or_default();
        prune(chan_win, config.per_channel_window_secs, now);
        if exceeded(
            chan_win,
            config.per_channel_limit,
            config.per_channel_window_secs,
        ) {
            let reason = format!(
                "per_channel limit {}/{}s exceeded",
                config.per_channel_limit, config.per_channel_window_secs
            );
            return Some(self.trip(config, reason, now));
        }

        prune(&mut self.global, config.global_window_secs, now);
        if exceeded(&self.global, config.global_limit, config.global_window_secs) {
            let reason = format!(
                "global limit {}/{}s exceeded",
                config.global_limit, config.global_window_secs
            );
            return Some(self.trip(config, reason, now));
        }
        None
    }

    fn trip(
        &mut self,
        config: &BreakerConfig,
        reason: String,
        now: OffsetDateTime,
    ) -> BreakerOutcome {
        let mut cooldown_until = None;
        if config.cooldown_secs > 0 {
            let until = now + Duration::seconds(config.cooldown_secs as i64);
            let trip = ChannelTrip {
                reason: reason.clone(),
                cooldown_until: until,
            };
            self.trips.insert(config.channel_id, trip);
            cooldown_until = Some(until);
        }
        BreakerOutcome::CircuitBlocked {
            reason,
            cooldown_until,
        }
    }

    fn record_wake(&mut self, event: &IngressEvent, config: &BreakerConfig, now: OffsetDateTime) {
        let sender_win = self
            .per_sender
            .entry((event.channel_id, event.sender_id.clone()))
            .or_default();
        prune(sender_win, config.per_sender_window_secs, now);
        sender_win.push_back(now);

        let chat_win = self
            .per_chat
            .entry((event.channel_id, event.chat_id.clone()))
            .or_default();
        prune(chat_win, config.per_chat_window_secs, now);
        chat_win.push_back(now);

        let chan_win = self.per_channel.entry(event.channel_id).or_default();
        prune(chan_win, config.per_channel_window_secs, now);
        chan_win.push_back(now);

        prune(&mut self.global, config.global_window_secs, now);
        self.global.push_back(now);
    }
}
