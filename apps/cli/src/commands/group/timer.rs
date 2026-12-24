use super::*;
use clap::{ArgGroup, Subcommand};
use workshop_core::{ActiveHours, TIMER_MAX_RUNS, parse_duration_secs};

#[derive(Subcommand)]
pub enum Timer {
    #[command(group(ArgGroup::new("schedule").required(true).multiple(false).args(["after", "at", "every"])))]
    Set {
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        at: Option<String>,
        #[arg(long)]
        every: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        prompt: String,
        #[arg(long)]
        max_runs: Option<u32>,
        #[arg(long)]
        active_hours: Option<String>,
        #[arg(long)]
        group: Option<String>,
    },
    List {
        #[arg(long)]
        group: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        include_inactive: bool,
    },
    Cancel {
        id: Uuid,
    },
}

fn build_set_payload(
    after: Option<&str>,
    at: Option<&str>,
    every: Option<&str>,
    prompt: &str,
    max_runs: Option<u32>,
    active_hours: Option<&str>,
    group_id: Option<Uuid>,
) -> Result {
    let mut body = json!({"prompt": prompt});
    if let Some(gid) = group_id {
        body["group_id"] = json!(gid);
    }
    if let Some(raw) = active_hours {
        ActiveHours::parse(raw)?;
        body["active_hours"] = json!(raw);
    }
    if let Some(raw) = after {
        let secs = parse_duration_secs(raw)?;
        if max_runs.is_some_and(|n| n != 1) {
            return Err("one-shot timer max_runs must be 1".into());
        }
        body["delay_secs"] = json!(secs);
        return Ok(body);
    }
    if let Some(raw) = at {
        let parsed = time::OffsetDateTime::parse(
            raw.trim(),
            &time::format_description::well_known::Rfc3339,
        )?;
        if max_runs.is_some_and(|n| n != 1) {
            return Err("one-shot timer max_runs must be 1".into());
        }
        body["fire_at"] = json!(parsed.format(&time::format_description::well_known::Rfc3339)?);
        return Ok(body);
    }
    let raw = every.ok_or("provide one of --after, --at, or --every")?;
    let secs = parse_duration_secs(raw)?;
    let runs = max_runs.ok_or("--max-runs is required when using --every")?;
    if !(1..=TIMER_MAX_RUNS).contains(&runs) {
        return Err(format!("--max-runs must be within 1..={TIMER_MAX_RUNS}").into());
    }
    body["interval_secs"] = json!(secs);
    body["max_runs"] = json!(runs);
    Ok(body)
}

pub async fn execute(c: &Client, cmd: &Timer) -> Result {
    match cmd {
        Timer::Set {
            after,
            at,
            every,
            prompt,
            max_runs,
            active_hours,
            group,
        } => {
            let group_id = match group.as_deref() {
                Some(raw) => Some(super::resolve_group(c, raw).await?),
                None => None,
            };
            let body = build_set_payload(
                after.as_deref(),
                at.as_deref(),
                every.as_deref(),
                prompt,
                *max_runs,
                active_hours.as_deref(),
                group_id,
            )?;
            c.post("timers", body).await
        }
        Timer::List {
            group,
            all,
            include_inactive,
        } => {
            let mut query = Vec::new();
            if let Some(raw) = group.as_deref() {
                query.push(format!("group_id={}", super::resolve_group(c, raw).await?));
            }
            if *all {
                query.push("all=true".into());
            }
            if *include_inactive {
                query.push("include_inactive=true".into());
            }
            let path = if query.is_empty() {
                "timers".into()
            } else {
                format!("timers?{}", query.join("&"))
            };
            c.get(&path).await
        }
        Timer::Cancel { id } => c.delete(&format!("timers/{id}")).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_payload_validates_modes_and_max_runs() {
        let one = build_set_payload(Some("90s"), None, None, "check", None, None, None).unwrap();
        assert_eq!(one["delay_secs"], 90);
        let rec = build_set_payload(
            None,
            None,
            Some("15m"),
            "poll",
            Some(4),
            Some("09:00-22:00+08:00"),
            None,
        )
        .unwrap();
        assert_eq!(rec["interval_secs"], 900);
        assert_eq!(rec["max_runs"], 4);
        assert_eq!(rec["active_hours"], "09:00-22:00+08:00");
        assert!(build_set_payload(None, None, Some("10m"), "poll", None, None, None).is_err());
        assert!(build_set_payload(None, None, Some("10m"), "poll", Some(25), None, None).is_err());
        assert!(build_set_payload(Some("2m"), None, None, "check", Some(2), None, None).is_err());
    }

    #[test]
    fn cli_parses_timer_subcommands_and_mutual_exclusion() {
        let ok = Cli::try_parse_from([
            "workshop",
            "timer",
            "set",
            "--every",
            "10m",
            "--max-runs",
            "3",
            "--prompt",
            "check",
        ]);
        assert!(ok.is_ok());
        let conflict = Cli::try_parse_from([
            "workshop", "timer", "set", "--after", "5m", "--every", "10m", "--prompt", "check",
        ]);
        assert!(conflict.is_err());
        assert!(Cli::try_parse_from(["workshop", "timer", "list", "--all"]).is_ok());
        let id = "00000000-0000-0000-0000-000000000001";
        assert!(Cli::try_parse_from(["workshop", "timer", "cancel", id]).is_ok());
    }
}
