use crate::{Error, Result, Store};
use rusqlite::{OptionalExtension, params};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use workshop_core::{Person, PersonId, PersonUpsert};

fn decode(row: &rusqlite::Row<'_>) -> rusqlite::Result<Person> {
    let created_at = OffsetDateTime::parse(&row.get::<_, String>(12)?, &Rfc3339)
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    let updated_at = OffsetDateTime::parse(&row.get::<_, String>(13)?, &Rfc3339)
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(Person {
        id: row
            .get::<_, String>(0)?
            .parse()
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        handle: row.get(1)?,
        name: row.get(2)?,
        pronoun: row.get(3)?,
        role: row.get(4)?,
        domains: serde_json::from_str(&row.get::<_, String>(5)?).unwrap_or_default(),
        collaboration_scope: row.get(6)?,
        feishu_open_id: row.get(7)?,
        feishu_p2p_chat_id: row.get(8)?,
        forgejo_login: row.get(9)?,
        github_login: row.get(10)?,
        email: row.get(11)?,
        created_at,
        updated_at,
    })
}

const SELECT: &str = "SELECT id,handle,name,pronoun,role,domains_json,collaboration_scope,feishu_open_id,feishu_p2p_chat_id,forgejo_login,github_login,email,created_at,updated_at FROM people";

impl Store {
    pub fn get_person(&self, key: &str) -> Result<Option<Person>> {
        let sql = format!(
            "{SELECT} WHERE lower(handle)=lower(?) OR lower(email)=lower(?) OR lower(forgejo_login)=lower(?) OR lower(github_login)=lower(?) OR lower(name)=lower(?) OR id=? OR feishu_open_id=? OR feishu_p2p_chat_id=? LIMIT 1"
        );
        Ok(self
            .0
            .query_row(
                &sql,
                params![key, key, key, key, key, key, key, key],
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
            sql.push_str(" AND (lower(handle) LIKE lower(?) OR lower(name) LIKE lower(?) OR lower(role) LIKE lower(?))");
            let q = format!("%{query}%");
            args.extend([q.clone(), q.clone(), q]);
        }
        sql.push_str(" ORDER BY id LIMIT ?");
        args.push(limit.clamp(1, 1000).to_string());
        let mut stmt = self.0.prepare(&sql)?;
        Ok(stmt
            .query_map(rusqlite::params_from_iter(args), decode)?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn upsert_person(&mut self, handle: &str, patch: &PersonUpsert) -> Result<Person> {
        let handle = handle.trim().to_ascii_lowercase();
        if !handle
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            || handle.len() > 64
            || !handle
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-_".contains(c))
        {
            return Err(Error::Conflict);
        }
        let now = OffsetDateTime::now_utc();
        self.atomic(|db| {
            let existing = db.query_row(&format!("{SELECT} WHERE handle=?"), [&handle], decode).optional()?;
            let mut person = match existing { Some(p) => p, None => Person { id: PersonId::new(), handle: handle.clone(), name: patch.name.clone().filter(|name| !name.trim().is_empty()).ok_or(Error::Conflict)?, pronoun: None, role: None, domains: Vec::new(), collaboration_scope: None, feishu_open_id: None, feishu_p2p_chat_id: None, forgejo_login: None, github_login: None, email: None, created_at: now, updated_at: now } };
            if let Some(v) = &patch.name { if v.trim().is_empty() { return Err(Error::Conflict); } person.name = v.trim().to_string(); }
            if let Some(v) = &patch.pronoun { person.pronoun = Some(v.clone()); }
            if let Some(v) = &patch.role { person.role = Some(v.clone()); }
            if let Some(v) = &patch.collaboration_scope { person.collaboration_scope = Some(v.clone()); }
            if let Some(v) = &patch.feishu_open_id { person.feishu_open_id = Some(v.clone()); }
            if let Some(v) = &patch.feishu_p2p_chat_id { person.feishu_p2p_chat_id = Some(v.clone()); }
            if let Some(v) = &patch.forgejo_login { person.forgejo_login = Some(v.clone()); }
            if let Some(v) = &patch.github_login { person.github_login = Some(v.clone()); }
            if let Some(v) = &patch.email { person.email = Some(v.clone()); }
            if let Some(v) = &patch.domains { person.domains = v.clone(); }
            if patch.clear_domains { person.domains.clear(); }
            for domain in &patch.add_domains { if !person.domains.contains(domain) { person.domains.push(domain.clone()); } }
            person.updated_at = now;
            db.execute("INSERT INTO people(id,handle,name,pronoun,role,domains_json,collaboration_scope,feishu_open_id,feishu_p2p_chat_id,forgejo_login,github_login,email,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(handle) DO UPDATE SET name=excluded.name,pronoun=excluded.pronoun,role=excluded.role,domains_json=excluded.domains_json,collaboration_scope=excluded.collaboration_scope,feishu_open_id=excluded.feishu_open_id,feishu_p2p_chat_id=excluded.feishu_p2p_chat_id,forgejo_login=excluded.forgejo_login,github_login=excluded.github_login,email=excluded.email,updated_at=excluded.updated_at", params![person.id.to_string(),person.handle,person.name,person.pronoun,person.role,serde_json::to_string(&person.domains)?,person.collaboration_scope,person.feishu_open_id,person.feishu_p2p_chat_id,person.forgejo_login,person.github_login,person.email,person.created_at.format(&Rfc3339).unwrap(),person.updated_at.format(&Rfc3339).unwrap()])?;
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
            role: Some("qa".into()),
            domains: Some(vec!["testing".into()]),
            feishu_open_id: Some("open-1".into()),
            ..Default::default()
        };
        let person = store.upsert_person("alice", &initial).unwrap();
        let domains = PersonUpsert {
            add_domains: vec!["platform".into(), "testing".into()],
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
        assert_eq!(store.get_person("open-1").unwrap().unwrap().name, "Alice");
        let blank = PersonUpsert {
            name: Some(" ".into()),
            ..Default::default()
        };
        assert!(store.upsert_person("bob", &blank).is_err());
        let blank_update = PersonUpsert {
            name: Some("  ".into()),
            ..Default::default()
        };
        assert!(store.upsert_person("alice", &blank_update).is_err());
    }
}
