use std::fmt;

pub const HUMAN_HANDLE: &str = "hanyuanxi";
pub const HUMAN_TAG: &str = "hanyuanxi#human";
pub const HUMAN_ALIASES: [&str; 4] = [HUMAN_TAG, "operator", HUMAN_HANDLE, "human"];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", content = "name", rename_all = "snake_case")]
pub enum IdentityTag {
    Human(String),
    Agent(String),
}

fn strip_tag_suffix<'a>(raw: &'a str, lower: &str, upper: &str) -> &'a str {
    let trimmed = raw.trim();
    trimmed
        .strip_suffix(lower)
        .or_else(|| trimmed.strip_suffix(upper))
        .unwrap_or(trimmed)
}

impl IdentityTag {
    pub fn human() -> Self {
        Self::Human(HUMAN_HANDLE.to_string())
    }

    pub fn agent(name: impl Into<String>) -> Self {
        Self::Agent(name.into())
    }

    pub fn display(&self) -> String {
        match self {
            Self::Human(raw) => match strip_tag_suffix(raw, "#human", "#HUMAN") {
                "" => HUMAN_HANDLE.to_string(),
                name => name.to_string(),
            },
            Self::Agent(raw) => strip_tag_suffix(raw, "#agent", "#AGENT").to_string(),
        }
    }

    pub fn canonical(&self) -> String {
        match self {
            Self::Human(_) => format!("{}#human", self.display()),
            Self::Agent(_) => format!("{}#agent", self.display()),
        }
    }
}

impl fmt::Display for IdentityTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

pub fn is_human_mention(raw: &str) -> bool {
    let key = raw.trim().trim_start_matches('@');
    key.eq_ignore_ascii_case(HUMAN_HANDLE)
        || key.eq_ignore_ascii_case(HUMAN_TAG)
        || key.eq_ignore_ascii_case("operator")
        || key.eq_ignore_ascii_case("human")
}

pub fn is_reserved_agent_name(raw: &str) -> bool {
    let key = raw.trim().trim_start_matches('@');
    is_human_mention(key) || key.eq_ignore_ascii_case("system") || key.eq_ignore_ascii_case("all")
}

pub fn normalize_human_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || is_human_mention(trimmed) {
        HUMAN_HANDLE.to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_tag_display_and_canonical() {
        let human = IdentityTag::human();
        assert_eq!(human.display(), "hanyuanxi");
        assert_eq!(human.to_string(), "hanyuanxi");
        assert_eq!(human.canonical(), "hanyuanxi#human");

        let explicit = IdentityTag::Human("hanyuanxi#human".into());
        assert_eq!(explicit.display(), "hanyuanxi");
        assert_eq!(explicit.canonical(), "hanyuanxi#human");

        let agent = IdentityTag::agent("atlas");
        assert_eq!(agent.display(), "atlas");
        assert_eq!(agent.canonical(), "atlas#agent");
    }

    #[test]
    fn human_mentions_and_reserved_names() {
        for raw in [
            "hanyuanxi",
            "@hanyuanxi",
            "Hanyuanxi#human",
            "@hanyuanxi#human",
            "operator",
            "@Operator",
            "human",
            "@HUMAN",
        ] {
            assert!(is_human_mention(raw), "{raw}");
            assert!(is_reserved_agent_name(raw), "{raw}");
            assert_eq!(normalize_human_label(raw), "hanyuanxi");
        }
        for reserved in ["system", "SYSTEM", "all", "@all"] {
            assert!(!is_human_mention(reserved), "{reserved}");
            assert!(is_reserved_agent_name(reserved), "{reserved}");
        }
        for allowed in ["atlas", "Leader", "scout-1", "deputy"] {
            assert!(!is_human_mention(allowed), "{allowed}");
            assert!(!is_reserved_agent_name(allowed), "{allowed}");
        }
    }
}
