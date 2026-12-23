use crate::{Error, Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{Person, PersonId, PersonUpsert, ProfileTrust};

fn has_column(tx: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = tx.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if row.get::<_, String>(1)? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn migrate(tx: &Connection) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE IF NOT EXISTS people(id TEXT PRIMARY KEY,handle TEXT NOT NULL UNIQUE,name TEXT NOT NULL,nickname TEXT,pronoun TEXT,role TEXT,domains_json TEXT NOT NULL DEFAULT '[]',collaboration_scope TEXT,feishu_open_id TEXT,feishu_p2p_chat_id TEXT,forgejo_login TEXT,github_login TEXT,email TEXT,trust TEXT NOT NULL DEFAULT 'verified',created_at TEXT NOT NULL,updated_at TEXT NOT NULL);CREATE INDEX IF NOT EXISTS idx_people_feishu_open_id ON people(feishu_open_id);CREATE INDEX IF NOT EXISTS idx_people_feishu_p2p_chat_id ON people(feishu_p2p_chat_id);CREATE INDEX IF NOT EXISTS idx_people_forgejo_login ON people(forgejo_login);CREATE INDEX IF NOT EXISTS idx_people_github_login ON people(github_login);CREATE INDEX IF NOT EXISTS idx_people_email ON people(email);")?;
    if !has_column(tx, "people", "nickname")? {
        tx.execute_batch("ALTER TABLE people ADD COLUMN nickname TEXT;")?;
    }
    if !has_column(tx, "people", "trust")? {
        tx.execute_batch("ALTER TABLE people ADD COLUMN trust TEXT NOT NULL DEFAULT 'verified';")?;
    }
    Ok(())
}

fn decode(row: &rusqlite::Row<'_>) -> rusqlite::Result<Person> {
    let created_at = OffsetDateTime::parse(&row.get::<_, String>(14)?, &Rfc3339)
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    let updated_at = OffsetDateTime::parse(&row.get::<_, String>(15)?, &Rfc3339)
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    let trust = row
        .get::<_, String>(13)
        .ok()
        .and_then(|s| ProfileTrust::parse(&s))
        .unwrap_or(ProfileTrust::Verified);
    Ok(Person {
        id: row
            .get::<_, String>(0)?
            .parse()
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        handle: row.get(1)?,
        name: row.get(2)?,
        nickname: row.get(3)?,
        pronoun: row.get(4)?,
        role: row.get(5)?,
        domains: serde_json::from_str(&row.get::<_, String>(6)?).unwrap_or_default(),
        collaboration_scope: row.get(7)?,
        feishu_open_id: row.get(8)?,
        feishu_p2p_chat_id: row.get(9)?,
        forgejo_login: row.get(10)?,
        github_login: row.get(11)?,
        email: row.get(12)?,
        trust,
        created_at,
        updated_at,
    })
}

const SELECT: &str = "SELECT id,handle,name,nickname,pronoun,role,domains_json,collaboration_scope,feishu_open_id,feishu_p2p_chat_id,forgejo_login,github_login,email,trust,created_at,updated_at FROM people";

pub fn slugify_handle(raw: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

fn valid_handle(handle: &str) -> bool {
    handle
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && handle.len() <= 64
        && handle
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-_".contains(c))
}

fn new_person(
    handle: String,
    patch: &PersonUpsert,
    trust: ProfileTrust,
    now: OffsetDateTime,
) -> Result<Person> {
    let name = patch
        .name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .ok_or(Error::Conflict)?;
    Ok(Person {
        id: PersonId::new(),
        handle,
        name,
        nickname: None,
        pronoun: None,
        role: None,
        domains: Vec::new(),
        collaboration_scope: None,
        feishu_open_id: None,
        feishu_p2p_chat_id: None,
        forgejo_login: None,
        github_login: None,
        email: None,
        trust,
        created_at: now,
        updated_at: now,
    })
}

fn apply_patch(person: &mut Person, patch: &PersonUpsert, trust: ProfileTrust) -> Result<()> {
    if let Some(v) = &patch.name {
        if v.trim().is_empty() {
            return Err(Error::Conflict);
        }
        person.name = v.trim().to_string();
    }
    if patch.clear_nickname {
        person.nickname = None;
    } else if let Some(v) = &patch.nickname {
        let trimmed = v.trim();
        person.nickname = (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    if let Some(v) = &patch.pronoun {
        person.pronoun = Some(v.clone());
    }
    if let Some(v) = &patch.role {
        person.role = Some(v.clone());
    }
    if let Some(v) = &patch.collaboration_scope {
        person.collaboration_scope = Some(v.clone());
    }
    if let Some(v) = &patch.feishu_open_id {
        person.feishu_open_id = Some(v.clone());
    }
    if let Some(v) = &patch.feishu_p2p_chat_id {
        person.feishu_p2p_chat_id = Some(v.clone());
    }
    if let Some(v) = &patch.forgejo_login {
        person.forgejo_login = Some(v.clone());
    }
    if let Some(v) = &patch.github_login {
        person.github_login = Some(v.clone());
    }
    if let Some(v) = &patch.email {
        person.email = Some(v.clone());
    }
    if let Some(v) = &patch.domains {
        person.domains = v.clone();
    }
    if patch.clear_domains {
        person.domains.clear();
    }
    for domain in &patch.add_domains {
        if !person.domains.contains(domain) {
            person.domains.push(domain.clone());
        }
    }
    person.trust = trust;
    Ok(())
}

impl Store {
    pub fn get_person(&self, key: &str) -> Result<Option<Person>> {
        let sql = format!(
            "{SELECT} WHERE lower(handle)=lower(?) OR lower(email)=lower(?) OR lower(forgejo_login)=lower(?) OR lower(github_login)=lower(?) OR lower(name)=lower(?) OR lower(COALESCE(nickname,''))=lower(?) OR id=? OR feishu_open_id=? OR feishu_p2p_chat_id=? LIMIT 1"
        );
        Ok(self
            .0
            .query_row(
                &sql,
                params![key, key, key, key, key, key, key, key, key],
                decode,
            )
            .optional()?)
    }
    pub fn get_person_by_channel(
        &self,
        open_id: Option<&str>,
        chat_id: Option<&str>,
    ) -> Result<Option<Person>> {
        Ok(self.0.query_row(&format!("{SELECT} WHERE (? IS NOT NULL AND feishu_open_id=?) OR (? IS NOT NULL AND feishu_p2p_chat_id=?) LIMIT 1"), params![open_id,open_id,chat_id,chat_id], decode).optional()?)
    }
    pub fn list_people(
        &self,
        domain: Option<&str>,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<Person>> {
        let mut sql = format!("{SELECT} WHERE 1=1");
        let mut args: Vec<String> = Vec::new();
        if let Some(domain) = domain {
            sql.push_str(" AND EXISTS (SELECT 1 FROM json_each(domains_json) WHERE value=?)");
            args.push(domain.into());
        }
        if let Some(query) = query {
            sql.push_str(" AND (lower(handle) LIKE lower(?) OR lower(name) LIKE lower(?) OR lower(COALESCE(nickname,'')) LIKE lower(?) OR lower(role) LIKE lower(?))");
            let q = format!("%{query}%");
            args.extend([q.clone(), q.clone(), q.clone(), q]);
        }
        sql.push_str(" ORDER BY id LIMIT ?");
        args.push(limit.clamp(1, 1000).to_string());
        let mut stmt = self.0.prepare(&sql)?;
        Ok(stmt
            .query_map(rusqlite::params_from_iter(args), decode)?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn unique_person_handle(&self, patch: &PersonUpsert) -> Result<String> {
        let base = [
            patch.name.as_deref(),
            patch.feishu_open_id.as_deref(),
            patch.feishu_p2p_chat_id.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(slugify_handle)
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "contact".into());
        if self.get_person(&base)?.is_none() {
            return Ok(base);
        }
        for n in 2..1000 {
            let candidate = format!("{base}-{n}");
            if self.get_person(&candidate)?.is_none() {
                return Ok(candidate);
            }
        }
        Err(Error::Conflict)
    }
    pub fn upsert_person(&mut self, handle: &str, patch: &PersonUpsert) -> Result<Person> {
        let handle = handle.trim().to_ascii_lowercase();
        if !valid_handle(&handle) {
            return Err(Error::Conflict);
        }
        let now = OffsetDateTime::now_utc();
        self.atomic(|db| {
            let existing = db
                .query_row(&format!("{SELECT} WHERE handle=?"), [&handle], decode)
                .optional()?;
            let incoming_trust = patch.trust.unwrap_or(ProfileTrust::Inferred);
            if let Some(current) = existing.as_ref()
                && current.trust.blocks(incoming_trust)
            {
                return Ok(current.clone());
            }
            let mut person = match existing {
                Some(p) => p,
                None => new_person(handle.clone(), patch, incoming_trust, now)?,
            };
            apply_patch(&mut person, patch, incoming_trust)?;
            person.updated_at = now;
            db.execute("INSERT INTO people(id,handle,name,nickname,pronoun,role,domains_json,collaboration_scope,feishu_open_id,feishu_p2p_chat_id,forgejo_login,github_login,email,trust,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(handle) DO UPDATE SET name=excluded.name,nickname=excluded.nickname,pronoun=excluded.pronoun,role=excluded.role,domains_json=excluded.domains_json,collaboration_scope=excluded.collaboration_scope,feishu_open_id=excluded.feishu_open_id,feishu_p2p_chat_id=excluded.feishu_p2p_chat_id,forgejo_login=excluded.forgejo_login,github_login=excluded.github_login,email=excluded.email,trust=excluded.trust,updated_at=excluded.updated_at", params![person.id.to_string(),person.handle,person.name,person.nickname,person.pronoun,person.role,serde_json::to_string(&person.domains)?,person.collaboration_scope,person.feishu_open_id,person.feishu_p2p_chat_id,person.forgejo_login,person.github_login,person.email,person.trust.as_str(),person.created_at.format(&Rfc3339).unwrap(),person.updated_at.format(&Rfc3339).unwrap()])?;
            Ok(person)
        })
    }
    pub fn delete_person(&self, handle: &str) -> Result<bool> {
        Ok(self
            .0
            .execute("DELETE FROM people WHERE lower(handle)=lower(?)", [handle])?
            == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_domains_and_lookup_preserve_fields() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(dir.path().join("state")).unwrap();
        let initial = PersonUpsert {
            name: Some("Alice".into()),
            nickname: Some("ali".into()),
            role: Some("qa".into()),
            domains: Some(vec!["testing".into()]),
            feishu_open_id: Some("open-1".into()),
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        };
        let person = store.upsert_person("alice", &initial).unwrap();
        assert_eq!(person.nickname.as_deref(), Some("ali"));
        assert_eq!(person.trust, ProfileTrust::Verified);

        let blocked = PersonUpsert {
            name: Some("Wrong Name".into()),
            nickname: Some("bad".into()),
            role: Some("intern".into()),
            clear_domains: true,
            trust: Some(ProfileTrust::Inferred),
            ..Default::default()
        };
        let kept = store.upsert_person("alice", &blocked).unwrap();
        assert_eq!(kept.name, "Alice");
        assert_eq!(kept.nickname.as_deref(), Some("ali"));
        assert_eq!(kept.role.as_deref(), Some("qa"));
        assert_eq!(kept.domains, vec!["testing"]);
        assert_eq!(kept.trust, ProfileTrust::Verified);

        let domains = PersonUpsert {
            add_domains: vec!["platform".into(), "testing".into()],
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        };
        let updated = store.upsert_person("alice", &domains).unwrap();
        assert_eq!(updated.name, "Alice");
        assert_eq!(updated.role.as_deref(), Some("qa"));
        assert_eq!(updated.domains, vec!["testing", "platform"]);
        assert_eq!(
            store
                .get_person(&person.id.to_string())
                .unwrap()
                .unwrap()
                .handle,
            "alice"
        );
        assert_eq!(store.get_person("ali").unwrap().unwrap().name, "Alice");
        assert_eq!(store.get_person("open-1").unwrap().unwrap().name, "Alice");
        let clear = PersonUpsert {
            clear_nickname: true,
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        };
        let cleared = store.upsert_person("alice", &clear).unwrap();
        assert_eq!(cleared.nickname, None);
        let blank = PersonUpsert {
            name: Some(" ".into()),
            ..Default::default()
        };
        assert!(store.upsert_person("bob", &blank).is_err());
        let blank_update = PersonUpsert {
            name: Some("  ".into()),
            trust: Some(ProfileTrust::Verified),
            ..Default::default()
        };
        assert!(store.upsert_person("alice", &blank_update).is_err());
    }
}
