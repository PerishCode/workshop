use workshop_core::UsageBucket;

pub(crate) const HEAVY_WEIGHT: f64 = 25.0;

const TIER_HEAVY_KEYS: &[&str] = &[
    "gpt-6.3-astra",
    "codex-standard",
    "codex-heavy",
    "gemini-4-neon-high",
    "agy-neon-standard",
    "gemini-4-carbon-high",
    "carbon-high",
    "agy-heavy",
    "opus",
];

const TIER_LIGHT_KEYS: &[&str] = &[
    "gemini-helium-medium",
    "agy-light",
    "gpt-6.2-sol",
    "codex-light",
];

const TIER_MICRO_KEYS: &[&str] = &["deepseek", "flash", "lite", "mini"];

pub(crate) fn weighted_units(billable: u64, weight: f64) -> u64 {
    if billable == 0 || !weight.is_finite() || weight <= 0.0 {
        return 0;
    }
    (billable as f64 * weight).round() as u64
}

pub(crate) fn effective_weight(weighted_quota_units: u64, billable_tokens: u64) -> f64 {
    if billable_tokens == 0 {
        return 0.0;
    }
    (weighted_quota_units as f64 / billable_tokens as f64 * 100.0).round() / 100.0
}

pub(crate) fn finalize_buckets(buckets: &mut [UsageBucket]) {
    for bucket in buckets {
        bucket.effective_weight =
            effective_weight(bucket.weighted_quota_units, bucket.billable_tokens);
    }
}

fn split_key(raw: &str) -> (&str, &str) {
    match raw.find(':') {
        Some(pos) if pos > 0 => (&raw[..pos], &raw[pos + 1..]),
        _ => ("", raw),
    }
}

fn has_any(text: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|p| text.contains(p))
}

fn has_pi_word(text: &str) -> bool {
    let bytes = text.as_bytes();
    let sep = |b: u8| b.is_ascii_whitespace() || matches!(b, b':' | b'/' | b'-');
    for i in 0..bytes.len().saturating_sub(1) {
        if bytes[i] == b'p' && bytes[i + 1] == b'i' {
            let left = i == 0 || sep(bytes[i - 1]);
            let right = i + 2 == bytes.len() || sep(bytes[i + 2]);
            if left && right {
                return true;
            }
        }
    }
    false
}

pub(crate) fn quota_weight(
    key: Option<&str>,
    model: Option<&str>,
    harness: Option<&str>,
    tier: Option<&str>,
) -> f64 {
    let raw = key.unwrap_or("").trim().to_ascii_lowercase();
    let (ph, pm) = split_key(&raw);
    let h = harness
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| ph.to_string());
    let m = model
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| pm.to_string());
    let t = tier.unwrap_or("").trim().to_ascii_lowercase();
    let text = [&h, &m, raw.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if h == "pi"
        || text.contains("pi-light")
        || text.contains("pi-check")
        || text.contains("deepseek-flash")
        || (text.contains("deepseek") && matches!(t.as_str(), "micro" | "light"))
    {
        return 1.0;
    }
    if has_any(&text, TIER_HEAVY_KEYS) || t == "heavy" {
        return 25.0;
    }
    if text.contains("codex-sol-standard") || (text.contains("gpt-6.2-sol") && t == "standard") {
        return 8.0;
    }
    if has_any(&text, TIER_LIGHT_KEYS)
        || (text.contains("gpt-5") && !has_any(&text, &["mini", "lite", "flash"]))
    {
        return 3.0;
    }
    if has_any(&text, &["gemini-helium-high", "agy-standard", "sonnet"]) {
        return 8.0;
    }
    if has_any(&text, TIER_MICRO_KEYS) {
        return 1.0;
    }
    match t.as_str() {
        "light" => return 3.0,
        "micro" => return 1.0,
        "standard" => return 8.0,
        _ => {}
    }
    if has_any(&text, &["astra", "neon-high", "neon", "carbon"]) {
        return 25.0;
    }
    if has_pi_word(&text) {
        return 1.0;
    }
    8.0
}
