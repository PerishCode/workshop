use crate::PersonId;
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileTrust {
    #[default]
    Inferred,
    Verified,
}

impl ProfileTrust {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inferred => "inferred",
            Self::Verified => "verified",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "inferred" => Some(Self::Inferred),
            "verified" => Some(Self::Verified),
            _ => None,
        }
    }

    pub fn blocks(self, incoming: Self) -> bool {
        self == Self::Verified && incoming == Self::Inferred
    }
}

fn default_verified() -> ProfileTrust {
    ProfileTrust::Verified
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub handle: String,
    pub name: String,
    #[serde(default)]
    pub nickname: Option<String>,
    pub pronoun: Option<String>,
    pub role: Option<String>,
    pub domains: Vec<String>,
    pub collaboration_scope: Option<String>,
    pub feishu_open_id: Option<String>,
    pub feishu_p2p_chat_id: Option<String>,
    pub forgejo_login: Option<String>,
    pub github_login: Option<String>,
    pub email: Option<String>,
    #[serde(default = "default_verified")]
    pub trust: ProfileTrust,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

impl Person {
    pub fn format_profile_line(&self) -> String {
        let identity = match self
            .nickname
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(nick) => format!("{} ({nick})", self.handle),
            None => self.handle.clone(),
        };
        let mut parts = vec![
            identity,
            self.pronoun.clone().unwrap_or_default(),
            self.role.clone().unwrap_or_default(),
            self.domains.join(","),
        ];
        if let Some(scope) = self
            .collaboration_scope
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.push(scope.to_string());
        }
        parts.push(self.trust.as_str().to_string());
        parts.join(" | ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersonUpsert {
    pub name: Option<String>,
    pub nickname: Option<String>,
    #[serde(default)]
    pub clear_nickname: bool,
    pub pronoun: Option<String>,
    pub role: Option<String>,
    pub domains: Option<Vec<String>>,
    #[serde(default)]
    pub add_domains: Vec<String>,
    #[serde(default)]
    pub clear_domains: bool,
    pub collaboration_scope: Option<String>,
    pub feishu_open_id: Option<String>,
    pub feishu_p2p_chat_id: Option<String>,
    pub forgejo_login: Option<String>,
    pub github_login: Option<String>,
    pub email: Option<String>,
    pub trust: Option<ProfileTrust>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersonProfileSummary {
    pub handle: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    pub pronoun: Option<String>,
    pub role: Option<String>,
    pub domains: Vec<String>,
    pub collaboration_scope: Option<String>,
    #[serde(default)]
    pub trust: ProfileTrust,
}

impl From<&Person> for PersonProfileSummary {
    fn from(person: &Person) -> Self {
        Self {
            handle: person.handle.clone(),
            name: person.name.clone(),
            nickname: person.nickname.clone(),
            pronoun: person.pronoun.clone(),
            role: person.role.clone(),
            domains: person.domains.clone(),
            collaboration_scope: person.collaboration_scope.clone(),
            trust: person.trust,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_line_and_verified_lock_predicate() {
        let now = OffsetDateTime::now_utc();
        let person = Person {
            id: PersonId::new(),
            handle: "alice".into(),
            name: "Alice".into(),
            nickname: Some("ali".into()),
            pronoun: Some("she".into()),
            role: Some("Backend".into()),
            domains: vec!["infra".into(), "api".into()],
            collaboration_scope: None,
            feishu_open_id: None,
            feishu_p2p_chat_id: None,
            forgejo_login: None,
            github_login: None,
            email: None,
            trust: ProfileTrust::Verified,
            created_at: now,
            updated_at: now,
        };
        assert_eq!(
            person.format_profile_line(),
            "alice (ali) | she | Backend | infra,api | verified"
        );
        assert!(ProfileTrust::Verified.blocks(ProfileTrust::Inferred));
        assert!(!ProfileTrust::Verified.blocks(ProfileTrust::Verified));
        assert!(!ProfileTrust::Inferred.blocks(ProfileTrust::Inferred));
        assert!(!ProfileTrust::Inferred.blocks(ProfileTrust::Verified));
    }
}
