use std::{collections::BTreeMap, env, fs, path::PathBuf};
use workshop_core::{EnvEntry, HarnessKind};

pub const ROOT_SECRETARY_AGY_COMPACT: &str = "320K";
pub const LEADER_AGY_COMPACT: &str = "240K";
pub const DEFAULT_AGY_COMPACT: &str = "180K";

pub fn path() -> Option<PathBuf> {
    if let Some(custom) = env::var_os("WORKSHOP_PROFILE")
        && !custom.is_empty()
    {
        return Some(PathBuf::from(custom));
    }
    env::home_dir().map(|home| home.join(".config/workshop/profile"))
}

fn is_ident(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn strip_comment(raw: &str) -> &str {
    for (idx, ch) in raw.char_indices() {
        if ch == '#' && idx > 0 && raw[..idx].ends_with(char::is_whitespace) {
            return raw[..idx].trim_end();
        }
    }
    raw.trim_end()
}

fn parse_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        let val = rest.split_once('\'').map_or(rest, |(inner, _)| inner);
        return (!val.is_empty()).then(|| val.to_string());
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let mut end = rest.len();
        let mut escaped = false;
        for (idx, ch) in rest.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '"' {
                end = idx;
                break;
            }
        }
        let val = unescape(&rest[..end]);
        return (!val.is_empty()).then_some(val);
    }
    let val = strip_comment(trimmed);
    (!val.is_empty()).then(|| val.to_string())
}

pub fn parse(raw: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("unset ") {
            let key = strip_comment(rest.trim()).trim();
            if is_ident(key) {
                out.push((key.to_string(), None));
            }
            continue;
        }
        let assign = trimmed
            .strip_prefix("export ")
            .map_or(trimmed, str::trim_start);
        let Some((left, right)) = assign.split_once('=') else {
            continue;
        };
        let key = left.trim();
        if !is_ident(key) {
            continue;
        }
        out.push((key.to_string(), parse_value(right)));
    }
    out
}

fn applies(kind: HarnessKind, key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if upper.starts_with("WORKSHOP_") {
        return false;
    }
    if upper.starts_with("AGY_")
        || upper.starts_with("ANTIGRAVITY_")
        || upper.starts_with("GEMINI_")
    {
        return kind == HarnessKind::Antigravity;
    }
    if upper.starts_with("CODEX_") || upper.starts_with("OPENAI_") {
        return kind == HarnessKind::Codex;
    }
    if upper.starts_with("PI_") {
        return kind == HarnessKind::Pi;
    }
    true
}

fn is_secret(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    [
        "TOKEN",
        "SECRET",
        "KEY",
        "PASS",
        "AUTH",
        "COOKIE",
        "CREDENTIAL",
    ]
    .iter()
    .any(|part| upper.contains(part))
}

pub fn resolve_from(kind: HarnessKind, raw: Option<&str>) -> BTreeMap<String, (String, String)> {
    resolve_from_default(kind, raw, None)
}
pub fn resolve_from_default(
    kind: HarnessKind,
    raw: Option<&str>,
    compact: Option<&str>,
) -> BTreeMap<String, (String, String)> {
    let mut map = BTreeMap::new();
    if kind == HarnessKind::Antigravity {
        map.insert(
            "AGY_CLI_AUTO_COMPACT_OVERRIDE".into(),
            (
                compact.unwrap_or(DEFAULT_AGY_COMPACT).into(),
                "default".into(),
            ),
        );
    }
    let Some(body) = raw else {
        return map;
    };
    for (key, value) in parse(body) {
        if !applies(kind, &key) {
            continue;
        }
        match value {
            Some(val) => {
                map.insert(key, (val, "profile".into()));
            }
            None => {
                map.remove(&key);
            }
        }
    }
    map
}

pub fn resolve(kind: HarnessKind) -> BTreeMap<String, (String, String)> {
    resolve_role(kind, None)
}

pub fn resolve_role(
    kind: HarnessKind,
    compact: Option<&str>,
) -> BTreeMap<String, (String, String)> {
    let raw = path().and_then(|file| fs::read_to_string(file).ok());
    resolve_from_default(kind, raw.as_deref(), compact)
}

pub fn redacted(kind: HarnessKind) -> (Option<String>, Vec<EnvEntry>) {
    let file = path().map(|p| p.to_string_lossy().into_owned());
    let env = resolve(kind)
        .into_iter()
        .map(|(key, (value, source))| EnvEntry {
            value: if is_secret(&key) {
                "•••".into()
            } else {
                value
            },
            key,
            source,
        })
        .collect();
    (file, env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_overrides_scoping_and_redaction() {
        let agy_default = resolve_from(HarnessKind::Antigravity, None);
        assert_eq!(
            agy_default.get("AGY_CLI_AUTO_COMPACT_OVERRIDE"),
            Some(&(DEFAULT_AGY_COMPACT.into(), "default".into()))
        );
        let leader_default =
            resolve_from_default(HarnessKind::Antigravity, None, Some(LEADER_AGY_COMPACT));
        assert_eq!(
            leader_default.get("AGY_CLI_AUTO_COMPACT_OVERRIDE"),
            Some(&("240K".into(), "default".into()))
        );
        let root_default = resolve_from_default(
            HarnessKind::Antigravity,
            None,
            Some(ROOT_SECRETARY_AGY_COMPACT),
        );
        assert_eq!(
            root_default.get("AGY_CLI_AUTO_COMPACT_OVERRIDE"),
            Some(&("320K".into(), "default".into()))
        );
        assert_eq!(DEFAULT_AGY_COMPACT, "180K");
        assert_eq!(LEADER_AGY_COMPACT, "240K");
        assert_eq!(ROOT_SECRETARY_AGY_COMPACT, "320K");
        assert!(resolve_from(HarnessKind::Codex, None).is_empty());

        let sample = r#"
# Workshop runtime profile
export AGY_CLI_AUTO_COMPACT_OVERRIDE=360K # custom threshold
CODEX_LOG="debug"
OPENAI_API_KEY='sk-secret-123'
HTTPS_PROXY=http://127.0.0.1:7890
WORKSHOP_LEASE_TOKEN=spoofed
"#;
        let agy = resolve_from(HarnessKind::Antigravity, Some(sample));
        assert_eq!(
            agy.get("AGY_CLI_AUTO_COMPACT_OVERRIDE"),
            Some(&("360K".into(), "profile".into()))
        );
        for tier in [
            DEFAULT_AGY_COMPACT,
            LEADER_AGY_COMPACT,
            ROOT_SECRETARY_AGY_COMPACT,
        ] {
            let overridden =
                resolve_from_default(HarnessKind::Antigravity, Some(sample), Some(tier));
            assert_eq!(
                overridden.get("AGY_CLI_AUTO_COMPACT_OVERRIDE"),
                Some(&("360K".into(), "profile".into()))
            );
        }
        assert_eq!(
            agy.get("HTTPS_PROXY"),
            Some(&("http://127.0.0.1:7890".into(), "profile".into()))
        );
        assert!(!agy.contains_key("CODEX_LOG"));
        assert!(!agy.contains_key("OPENAI_API_KEY"));
        assert!(!agy.contains_key("WORKSHOP_LEASE_TOKEN"));

        let codex = resolve_from(HarnessKind::Codex, Some(sample));
        assert_eq!(
            codex.get("CODEX_LOG"),
            Some(&("debug".into(), "profile".into()))
        );
        assert_eq!(
            codex.get("OPENAI_API_KEY"),
            Some(&("sk-secret-123".into(), "profile".into()))
        );
        assert_eq!(
            codex.get("HTTPS_PROXY"),
            Some(&("http://127.0.0.1:7890".into(), "profile".into()))
        );
        assert!(!codex.contains_key("AGY_CLI_AUTO_COMPACT_OVERRIDE"));

        let cleared = resolve_from(
            HarnessKind::Antigravity,
            Some("unset AGY_CLI_AUTO_COMPACT_OVERRIDE\n"),
        );
        assert!(!cleared.contains_key("AGY_CLI_AUTO_COMPACT_OVERRIDE"));

        let emptied = resolve_from(
            HarnessKind::Antigravity,
            Some("AGY_CLI_AUTO_COMPACT_OVERRIDE=\n"),
        );
        assert!(!emptied.contains_key("AGY_CLI_AUTO_COMPACT_OVERRIDE"));

        assert!(is_secret("OPENAI_API_KEY"));
        assert!(is_secret("GITHUB_TOKEN"));
        assert!(!is_secret("AGY_CLI_AUTO_COMPACT_OVERRIDE"));
        assert!(!is_secret("HTTPS_PROXY"));
    }
}
