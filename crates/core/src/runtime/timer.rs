use crate::{AgentId, GroupId, TimerId};
use std::{fmt, str::FromStr};
use time::{Date, OffsetDateTime, Time, UtcOffset};

pub const TIMER_MIN_ONESHOT_SECS: u64 = 60;
pub const TIMER_MAX_ONESHOT_SECS: u64 = 30 * 86_400;
pub const TIMER_MIN_RECURRING_SECS: u64 = 600;
pub const TIMER_MAX_RUNS: u32 = 24;
pub const TIMER_GROUP_LIMIT: usize = 3;
pub const TIMER_PROMPT_MAX_CHARS: usize = 1000;
pub const TIMER_DEFAULT_QUOTA_FLOOR_PCT: f64 = 20.0;
pub const TIMER_MIN_DEFER_SECS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerKind {
    OneShot,
    Recurring,
}

impl TimerKind {
    pub fn slug(self) -> &'static str {
        match self {
            Self::OneShot => "one_shot",
            Self::Recurring => "recurring",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerStatus {
    Active,
    Completed,
    Cancelled,
    Expired,
}

impl TimerStatus {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }

    pub fn is_active(self) -> bool {
        self == Self::Active
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveHours {
    pub start_minute: u16,
    pub end_minute: u16,
    pub offset_secs: i32,
}

fn parse_clock(raw: &str) -> Result<u16, String> {
    let (h, m) = raw
        .split_once(':')
        .ok_or_else(|| format!("invalid time '{raw}': expected HH:MM"))?;
    if h.len() != 2 || m.len() != 2 {
        return Err(format!("invalid time '{raw}': expected HH:MM"));
    }
    let hour: u16 = h.parse().map_err(|_| format!("invalid hour in '{raw}'"))?;
    let min: u16 = m
        .parse()
        .map_err(|_| format!("invalid minute in '{raw}'"))?;
    if hour > 23 || min > 59 {
        return Err(format!("time out of range '{raw}'"));
    }
    Ok(hour * 60 + min)
}

fn parse_offset(raw: &str) -> Result<i32, String> {
    if raw == "Z" {
        return Ok(0);
    }
    let (sign, rest) = if let Some(r) = raw.strip_prefix('+') {
        (1, r)
    } else if let Some(r) = raw.strip_prefix('-') {
        (-1, r)
    } else {
        return Err(format!("invalid timezone offset '{raw}'"));
    };
    let (h, m) = rest
        .split_once(':')
        .ok_or_else(|| format!("invalid timezone offset '{raw}'"))?;
    if h.len() != 2 || m.len() != 2 {
        return Err(format!("invalid timezone offset '{raw}'"));
    }
    let hour: i32 = h
        .parse()
        .map_err(|_| format!("invalid offset hour '{raw}'"))?;
    let min: i32 = m
        .parse()
        .map_err(|_| format!("invalid offset minute '{raw}'"))?;
    if hour > 23 || min > 59 {
        return Err(format!("timezone offset out of range '{raw}'"));
    }
    Ok(sign * (hour * 3600 + min * 60))
}

fn split_tz(raw: &str) -> Option<(&str, &str)> {
    if let Some(body) = raw.strip_suffix('Z') {
        return Some((body, "Z"));
    }
    let bytes = raw.as_bytes();
    if bytes.len() < 6 {
        return None;
    }
    let idx = bytes.len() - 6;
    if matches!(bytes[idx], b'+' | b'-') {
        Some((&raw[..idx], &raw[idx..]))
    } else {
        None
    }
}

impl ActiveHours {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        let (span, tz) = split_tz(trimmed).ok_or_else(|| {
            format!("invalid active_hours '{trimmed}': expected HH:MM-HH:MM+TZ or HH:MM-HH:MMZ")
        })?;
        let (start_raw, end_raw) = span
            .split_once('-')
            .ok_or_else(|| format!("invalid active_hours '{trimmed}': expected start-end"))?;
        let start_minute = parse_clock(start_raw)?;
        let end_minute = parse_clock(end_raw)?;
        if start_minute == end_minute {
            return Err("active_hours start and end must differ".into());
        }
        let offset_secs = parse_offset(tz)?;
        Ok(Self {
            start_minute,
            end_minute,
            offset_secs,
        })
    }

    pub fn offset(self) -> UtcOffset {
        UtcOffset::from_whole_seconds(self.offset_secs).unwrap_or(UtcOffset::UTC)
    }

    pub fn contains(self, at: OffsetDateTime) -> bool {
        let local = at.to_offset(self.offset());
        let minute = u16::from(local.hour()) * 60 + u16::from(local.minute());
        if self.start_minute < self.end_minute {
            minute >= self.start_minute && minute < self.end_minute
        } else {
            minute >= self.start_minute || minute < self.end_minute
        }
    }

    pub fn next_open(self, at: OffsetDateTime) -> OffsetDateTime {
        if self.contains(at) {
            return at;
        }
        let offset = self.offset();
        let local = at.to_offset(offset);
        let minute = u16::from(local.hour()) * 60 + u16::from(local.minute());
        let date: Date = if minute < self.start_minute {
            local.date()
        } else {
            local.date().next_day().unwrap_or(local.date())
        };
        let open = Time::from_hms(
            (self.start_minute / 60) as u8,
            (self.start_minute % 60) as u8,
            0,
        )
        .unwrap_or(Time::MIDNIGHT);
        OffsetDateTime::new_in_offset(date, open, offset).to_offset(UtcOffset::UTC)
    }
}

impl fmt::Display for ActiveHours {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:02}:{:02}-{:02}:{:02}",
            self.start_minute / 60,
            self.start_minute % 60,
            self.end_minute / 60,
            self.end_minute % 60
        )?;
        if self.offset_secs == 0 {
            return f.write_str("Z");
        }
        let sign = if self.offset_secs >= 0 { '+' } else { '-' };
        let abs = self.offset_secs.abs();
        write!(f, "{sign}{:02}:{:02}", abs / 3600, (abs % 3600) / 60)
    }
}

impl FromStr for ActiveHours {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl serde::Serialize for ActiveHours {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> serde::Deserialize<'de> for ActiveHours {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

pub fn parse_duration_secs(raw: &str) -> Result<u64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("duration must not be empty".into());
    }
    let mut total: u64 = 0;
    let mut digits = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        if digits.is_empty() {
            return Err(format!("invalid duration '{trimmed}'"));
        }
        let value: u64 = digits
            .parse()
            .map_err(|_| format!("duration overflow in '{trimmed}'"))?;
        digits.clear();
        let unit: u64 = match ch {
            'd' => 86_400,
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => return Err(format!("unknown duration unit '{ch}' in '{trimmed}'")),
        };
        let part = value
            .checked_mul(unit)
            .ok_or_else(|| format!("duration overflow in '{trimmed}'"))?;
        total = total
            .checked_add(part)
            .ok_or_else(|| format!("duration overflow in '{trimmed}'"))?;
    }
    if !digits.is_empty() || total == 0 {
        return Err(format!("invalid duration '{trimmed}'"));
    }
    Ok(total)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Timer {
    pub id: TimerId,
    pub group_id: GroupId,
    pub target_agent_id: AgentId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by_agent_id: Option<AgentId>,
    pub kind: TimerKind,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_secs: Option<u64>,
    pub max_runs: u32,
    pub run_count: u32,
    #[serde(default)]
    pub quota_deferred_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_hours: Option<ActiveHours>,
    #[serde(with = "time::serde::rfc3339")]
    pub next_fire_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub last_fired_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub last_deferred_at: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_defer_reason: Option<String>,
    pub status: TimerStatus,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::format_description::well_known::Rfc3339;

    fn ts(raw: &str) -> OffsetDateTime {
        OffsetDateTime::parse(raw, &Rfc3339).unwrap()
    }

    #[test]
    fn duration_parser_accepts_compound_and_rejects_bad_inputs() {
        assert_eq!(parse_duration_secs("90s").unwrap(), 90);
        assert_eq!(parse_duration_secs("1m").unwrap(), 60);
        assert_eq!(parse_duration_secs("10m").unwrap(), 600);
        assert_eq!(parse_duration_secs("1h").unwrap(), 3600);
        assert_eq!(parse_duration_secs("2h30m").unwrap(), 9000);
        assert_eq!(parse_duration_secs("1d2h30m15s").unwrap(), 95415);
        assert!(parse_duration_secs("").is_err());
        assert!(parse_duration_secs("0s").is_err());
        assert!(parse_duration_secs("15").is_err());
        assert!(parse_duration_secs("5w").is_err());
        assert!(parse_duration_secs("-1m").is_err());
    }

    #[test]
    fn active_hours_same_day_and_wrap_around() {
        let day = ActiveHours::parse("09:00-22:00+08:00").unwrap();
        assert_eq!(day.to_string(), "09:00-22:00+08:00");
        assert!(day.contains(ts("2026-12-24T01:00:00Z")));
        assert!(!day.contains(ts("2026-12-24T00:59:00Z")));
        assert!(!day.contains(ts("2026-12-24T14:00:00Z")));
        assert_eq!(
            day.next_open(ts("2026-12-24T00:30:00Z")),
            ts("2026-12-24T01:00:00Z")
        );
        assert_eq!(
            day.next_open(ts("2026-12-24T15:00:00Z")),
            ts("2026-12-25T01:00:00Z")
        );
        let night = ActiveHours::parse("22:00-06:00Z").unwrap();
        assert_eq!(night.to_string(), "22:00-06:00Z");
        assert!(night.contains(ts("2026-12-24T23:00:00Z")));
        assert!(night.contains(ts("2026-12-24T05:59:00Z")));
        assert!(!night.contains(ts("2026-12-24T12:00:00Z")));
        assert_eq!(
            night.next_open(ts("2026-12-24T12:00:00Z")),
            ts("2026-12-24T22:00:00Z")
        );
        assert!(ActiveHours::parse("09:00-09:00Z").is_err());
        assert!(ActiveHours::parse("25:00-26:00Z").is_err());
    }
}
