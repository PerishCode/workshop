use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

pub(crate) const DEFAULT_SESSION_LIMIT: usize = 25;
pub(crate) const DEFAULT_GROUP_LIMIT: usize = 60;
pub(crate) const DEFAULT_WINDOW_SECS: u64 = 60;
pub(crate) const RATE_LIMITED_CODE: &str = "channel_read_rate_limited";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReadLimitDenied {
    pub(crate) scope: &'static str,
    pub(crate) limit: usize,
    pub(crate) window_secs: u64,
    pub(crate) retry_after_secs: u64,
}

impl ReadLimitDenied {
    pub(crate) fn body(&self) -> Value {
        json!({
            "error": "channel read rate limit exceeded",
            "code": RATE_LIMITED_CODE,
            "scope": self.scope,
            "limit": self.limit,
            "window_secs": self.window_secs,
            "retry_after_secs": self.retry_after_secs,
        })
    }
}

#[derive(Default)]
struct State {
    sessions: HashMap<(String, String), VecDeque<Instant>>,
    groups: HashMap<(String, String), VecDeque<Instant>>,
    audits: HashMap<String, Instant>,
    last_sweep: Option<Instant>,
}

pub(crate) struct ReadLimiter {
    session_limit: usize,
    group_limit: usize,
    window: Duration,
    state: Mutex<State>,
}

impl Default for ReadLimiter {
    fn default() -> Self {
        Self::new(
            DEFAULT_SESSION_LIMIT,
            DEFAULT_GROUP_LIMIT,
            Duration::from_secs(DEFAULT_WINDOW_SECS),
        )
    }
}

fn parse_env_usize(key: &str, fallback: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(fallback)
}

fn parse_env_u64(key: &str, fallback: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(fallback)
}

fn prune(queue: &mut VecDeque<Instant>, now: Instant, window: Duration) {
    while let Some(&front) = queue.front() {
        if now.saturating_duration_since(front) >= window {
            queue.pop_front();
        } else {
            break;
        }
    }
}

fn retry_after_secs(oldest: Instant, window: Duration, now: Instant) -> u64 {
    let elapsed = now.saturating_duration_since(oldest);
    let remaining = window.saturating_sub(elapsed);
    let secs = remaining.as_secs();
    let ceil = if remaining.subsec_nanos() > 0 {
        secs.saturating_add(1)
    } else {
        secs
    };
    ceil.max(1)
}

fn sweep(state: &mut State, now: Instant, window: Duration) {
    state.sessions.retain(|_, q| {
        prune(q, now, window);
        !q.is_empty()
    });
    state.groups.retain(|_, q| {
        prune(q, now, window);
        !q.is_empty()
    });
    state
        .audits
        .retain(|_, at| now.saturating_duration_since(*at) < window);
    state.last_sweep = Some(now);
}

fn check_bucket(
    map: &mut HashMap<(String, String), VecDeque<Instant>>,
    key: &(String, String),
    scope: &'static str,
    limit: usize,
    window: Duration,
    now: Instant,
) -> Result<(), ReadLimitDenied> {
    let Some(q) = map.get_mut(key) else {
        return Ok(());
    };
    prune(q, now, window);
    if q.len() >= limit {
        let oldest = q.front().copied().unwrap_or(now);
        return Err(ReadLimitDenied {
            scope,
            limit,
            window_secs: window.as_secs().max(1),
            retry_after_secs: retry_after_secs(oldest, window, now),
        });
    }
    if q.is_empty() {
        map.remove(key);
    }
    Ok(())
}

impl ReadLimiter {
    pub(crate) fn new(session_limit: usize, group_limit: usize, window: Duration) -> Self {
        Self {
            session_limit: session_limit.max(1),
            group_limit: group_limit.max(1),
            window: window.max(Duration::from_secs(1)),
            state: Mutex::new(State::default()),
        }
    }

    pub(crate) fn from_env() -> Self {
        let session = parse_env_usize("WORKSHOP_CHANNEL_READ_SESSION_LIMIT", DEFAULT_SESSION_LIMIT);
        let group = parse_env_usize("WORKSHOP_CHANNEL_READ_GROUP_LIMIT", DEFAULT_GROUP_LIMIT);
        let window_secs = parse_env_u64("WORKSHOP_CHANNEL_READ_WINDOW_SECS", DEFAULT_WINDOW_SECS);
        Self::new(session, group, Duration::from_secs(window_secs))
    }

    pub(crate) fn check(
        &self,
        channel_scope: &str,
        session_key: &str,
        group_key: &str,
    ) -> Result<(), ReadLimitDenied> {
        self.check_at(channel_scope, session_key, group_key, Instant::now())
    }

    pub(crate) fn check_at(
        &self,
        channel_scope: &str,
        session_key: &str,
        group_key: &str,
        now: Instant,
    ) -> Result<(), ReadLimitDenied> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let needs_sweep = state
            .last_sweep
            .is_none_or(|last| now.saturating_duration_since(last) >= self.window);
        if needs_sweep {
            sweep(&mut state, now, self.window);
        }
        let s_key = (channel_scope.to_string(), session_key.to_string());
        let g_key = (channel_scope.to_string(), group_key.to_string());
        check_bucket(
            &mut state.sessions,
            &s_key,
            "session",
            self.session_limit,
            self.window,
            now,
        )?;
        check_bucket(
            &mut state.groups,
            &g_key,
            "group",
            self.group_limit,
            self.window,
            now,
        )?;
        state.sessions.entry(s_key).or_default().push_back(now);
        state.groups.entry(g_key).or_default().push_back(now);
        Ok(())
    }

    pub(crate) fn should_audit(&self, key: &str) -> bool {
        self.should_audit_at(key, Instant::now())
    }

    pub(crate) fn should_audit_at(&self, key: &str, now: Instant) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state
            .audits
            .retain(|_, at| now.saturating_duration_since(*at) < self.window);
        if state
            .audits
            .get(key)
            .is_some_and(|at| now.saturating_duration_since(*at) < self.window)
        {
            return false;
        }
        state.audits.insert(key.to_string(), now);
        true
    }

    #[cfg(test)]
    fn bucket_counts(&self) -> (usize, usize) {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        (state.sessions.len(), state.groups.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_boundary_and_retry_after() {
        let limiter = ReadLimiter::default();
        let start = Instant::now();
        for i in 0..25u64 {
            let at = start + Duration::from_secs(i);
            assert!(limiter.check_at("ch-a", "sess-1", "grp-a", at).is_ok());
        }
        let denied = limiter
            .check_at("ch-a", "sess-1", "grp-a", start + Duration::from_secs(30))
            .unwrap_err();
        assert_eq!(denied.scope, "session");
        assert_eq!(denied.limit, 25);
        assert_eq!(denied.window_secs, 60);
        assert_eq!(denied.retry_after_secs, 30);
        let body = denied.body();
        assert_eq!(body["code"], "channel_read_rate_limited");
        assert_eq!(body["scope"], "session");
        assert_eq!(body["retry_after_secs"], 30);
        let fractional = limiter
            .check_at(
                "ch-a",
                "sess-1",
                "grp-a",
                start + Duration::from_millis(47_200),
            )
            .unwrap_err();
        assert_eq!(fractional.retry_after_secs, 13);
    }

    #[test]
    fn group_limit_does_not_burn_session_slot() {
        let limiter = ReadLimiter::default();
        let start = Instant::now();
        for i in 0..25 {
            let t = start + Duration::from_millis(i * 10);
            assert!(limiter.check_at("ch-a", "sess-1", "grp-a", t).is_ok());
        }
        for i in 0..25 {
            let t = start + Duration::from_millis(300 + i * 10);
            assert!(limiter.check_at("ch-a", "sess-2", "grp-a", t).is_ok());
        }
        for i in 0..10 {
            let t = start + Duration::from_millis(600 + i * 10);
            assert!(limiter.check_at("ch-a", "sess-3", "grp-a", t).is_ok());
        }
        let denied = limiter
            .check_at("ch-a", "sess-3", "grp-a", start + Duration::from_secs(10))
            .unwrap_err();
        assert_eq!(denied.scope, "group");
        assert_eq!(denied.limit, 60);
        assert_eq!(denied.window_secs, 60);
        assert_eq!(denied.retry_after_secs, 50);
        let later = ReadLimiter::new(2, 1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(later.check_at("ch-a", "sess-a", "grp-a", t0).is_ok());
        let err = later
            .check_at("ch-a", "sess-b", "grp-a", t0 + Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(err.scope, "group");
        assert_eq!(later.bucket_counts(), (1, 1));
    }

    #[test]
    fn window_expiry_recovers_and_evicts_empty_buckets() {
        let limiter = ReadLimiter::new(2, 4, Duration::from_secs(10));
        let t0 = Instant::now();
        assert!(limiter.check_at("ch-a", "sess-1", "grp-a", t0).is_ok());
        assert!(
            limiter
                .check_at("ch-a", "sess-1", "grp-a", t0 + Duration::from_secs(1))
                .is_ok()
        );
        assert!(
            limiter
                .check_at("ch-a", "sess-1", "grp-a", t0 + Duration::from_secs(2))
                .is_err()
        );
        let after = t0 + Duration::from_secs(10);
        assert!(limiter.check_at("ch-a", "sess-1", "grp-a", after).is_ok());
        assert!(
            limiter
                .check_at("ch-a", "sess-1", "grp-a", after + Duration::from_secs(1))
                .is_ok()
        );
        assert!(
            limiter
                .check_at("ch-a", "sess-2", "grp-b", after + Duration::from_secs(20))
                .is_ok()
        );
        assert_eq!(limiter.bucket_counts(), (1, 1));
    }

    #[test]
    fn session_denial_does_not_burn_group_slot() {
        let limiter = ReadLimiter::new(1, 2, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(limiter.check_at("ch-a", "sess-1", "grp-a", t0).is_ok());
        let err = limiter
            .check_at("ch-a", "sess-1", "grp-a", t0 + Duration::from_secs(1))
            .unwrap_err();
        assert_eq!(err.scope, "session");
        assert!(
            limiter
                .check_at("ch-a", "sess-2", "grp-a", t0 + Duration::from_secs(2))
                .is_ok()
        );
    }

    #[test]
    fn audit_cooldown_bounds_repeated_events() {
        let limiter = ReadLimiter::new(1, 1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(limiter.should_audit_at("k1", t0));
        assert!(!limiter.should_audit_at("k1", t0 + Duration::from_secs(30)));
        assert!(limiter.should_audit_at("k2", t0 + Duration::from_secs(30)));
        assert!(limiter.should_audit_at("k1", t0 + Duration::from_secs(60)));
    }
}
