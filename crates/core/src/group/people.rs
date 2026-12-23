use crate::PersonId;
use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Person {
    pub id: PersonId,
    pub handle: String,
    pub name: String,
    pub pronoun: Option<String>,
    pub role: Option<String>,
    pub domains: Vec<String>,
    pub collaboration_scope: Option<String>,
    pub feishu_open_id: Option<String>,
    pub feishu_p2p_chat_id: Option<String>,
    pub forgejo_login: Option<String>,
    pub github_login: Option<String>,
    pub email: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersonUpsert {
    pub name: Option<String>,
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
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PersonProfileSummary {
    pub handle: String,
    pub name: String,
    pub pronoun: Option<String>,
    pub role: Option<String>,
    pub domains: Vec<String>,
    pub collaboration_scope: Option<String>,
}

impl From<&Person> for PersonProfileSummary {
    fn from(person: &Person) -> Self {
        Self {
            handle: person.handle.clone(),
            name: person.name.clone(),
            pronoun: person.pronoun.clone(),
            role: person.role.clone(),
            domains: person.domains.clone(),
            collaboration_scope: person.collaboration_scope.clone(),
        }
    }
}
