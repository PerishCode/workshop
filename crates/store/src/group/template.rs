use rusqlite::{Connection, OptionalExtension};
use workshop_core::{Effort, HarnessKind, Template, Tier};

const NEON: &str = "agy-neon-standard";
const OLD: &str = "Standard Antigravity Neon preset";
const DESC: &str =
    "Heavy Antigravity Neon preset reserved for non-leaf Group Leaders and Secretary Deputies.";

pub(crate) fn sync(db: &Connection) -> rusqlite::Result<()> {
    sync_pi(db)?;
    let row: Option<String> = db
        .query_row("SELECT data FROM templates WHERE name=?", [NEON], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(raw) = row else {
        return Ok(());
    };
    let Ok(mut tpl) = serde_json::from_str::<Template>(&raw) else {
        return Ok(());
    };
    let mut dirty = false;
    if tpl.tier != Tier::Heavy {
        tpl.tier = Tier::Heavy;
        dirty = true;
    }
    if tpl.description.contains(OLD) {
        tpl.description = DESC.into();
        dirty = true;
    }
    if !dirty {
        return Ok(());
    }
    let data = serde_json::to_string(&tpl).expect("serialize template");
    db.execute(
        "UPDATE templates SET data=? WHERE id=?",
        [data, tpl.id.to_string()],
    )?;
    Ok(())
}

fn sync_pi(db: &Connection) -> rusqlite::Result<()> {
    let row: Option<String> = db
        .query_row(
            "SELECT data FROM templates WHERE name=?",
            ["pi-light"],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(raw) = row {
        let Ok(mut tpl) = serde_json::from_str::<Template>(&raw) else {
            return Ok(());
        };
        if !tpl.builtin || tpl.tier == Tier::Micro {
            return Ok(());
        }
        tpl.tier = Tier::Micro;
        tpl.description = "Micro Pi preset for single-hop grep, watch, and status polling.".into();
        tpl.updated_at = time::OffsetDateTime::now_utc();
        let data = serde_json::to_string(&tpl).expect("serialize pi template");
        db.execute(
            "UPDATE templates SET data=? WHERE id=?",
            [data, tpl.id.to_string()],
        )?;
        return Ok(());
    }
    let now = time::OffsetDateTime::now_utc();
    let tpl = Template {
        id: workshop_core::TemplateId::new(),
        name: "pi-light".into(),
        harness: HarnessKind::Pi,
        tier: Tier::Micro,
        model: "deepseek-flash".into(),
        effort: Effort::Low,
        description: "Micro Pi preset for single-hop grep, watch, and status polling.".into(),
        context: String::new(),
        builtin: true,
        provider_id: None,
        created_at: now,
        updated_at: now,
    };
    db.execute(
        "INSERT INTO templates(data) VALUES (?)",
        [serde_json::to_string(&tpl).expect("serialize pi template")],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use time::OffsetDateTime;
    use workshop_core::{Effort, HarnessKind, TemplateId};

    #[test]
    fn sync_retiers_neon_preserving_model_and_id() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let now = OffsetDateTime::now_utc();
        let neon = Template {
            id: TemplateId::new(),
            name: NEON.into(),
            harness: HarnessKind::Antigravity,
            tier: Tier::Standard,
            model: "gemini-4-neon-high".into(),
            effort: Effort::High,
            description: "Standard Antigravity Neon preset for seats.".into(),
            context: String::new(),
            builtin: false,
            provider_id: None,
            created_at: now,
            updated_at: now,
        };
        db.create_template(&neon).unwrap();
        drop(db);

        let reopened = Store::open(&path).unwrap();
        let synced = reopened.find_template(NEON).unwrap().unwrap();
        assert_eq!(synced.id, neon.id);
        assert_eq!(synced.model, "gemini-4-neon-high");
        assert_eq!(synced.tier, Tier::Heavy);
        assert_eq!(synced.description, DESC);
        assert_eq!(synced.created_at, neon.created_at);
        let std = reopened.find_template("agy-standard").unwrap().unwrap();
        assert_eq!(std.tier, Tier::Standard);
        assert_eq!(std.model, "gemini-helium-high");
        drop(reopened);

        let again = Store::open(&path).unwrap();
        assert_eq!(again.find_template(NEON).unwrap().unwrap(), synced);
    }

    #[test]
    fn sync_retiers_builtin_pi_preserving_model_and_id() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let existing = db.find_template("pi-light").unwrap().unwrap();
        let mut legacy = existing.clone();
        legacy.tier = Tier::Light;
        legacy.model = "legacy-pi-model".into();
        db.update_template(&legacy).unwrap();
        drop(db);
        let reopened = Store::open(&path).unwrap();
        let synced = reopened.find_template("pi-light").unwrap().unwrap();
        assert_eq!(synced.id, existing.id);
        assert_eq!(synced.model, "legacy-pi-model");
        assert_eq!(synced.tier, Tier::Micro);
    }
}
