use rusqlite::{Connection, OptionalExtension};
use time::OffsetDateTime;
use workshop_core::{Effort, HarnessKind, ProviderId, Template, TemplateId, Tier};

const NEON: &str = "agy-neon-standard";
const OLD: &str = "Standard Antigravity Neon preset";
const DESC: &str =
    "Heavy Antigravity Neon preset reserved for non-leaf Group Leaders and Secretary Deputies.";
const CODEX_SOL: &str = "codex-sol-standard";
const CODEX_SOL_DESC: &str = "Standard Codex preset (gpt-6.2-sol, high effort, ~8x) for multi-module implementation, debugging, and deep reviews — balanced peer to agy-standard.";
const PI_LIGHT: &str = "pi-light";
const PI_LIGHT_DESC: &str = "Micro Pi preset for single-hop grep, watch, and status polling.";
const PI_CHECK: &str = "pi-check";
const PI_CHECK_DESC: &str = "1x Pi read-only check & synthesis preset (deepseek-flash). For known-coordinate static checklists, PR diff gate scans, YAML/SQL/config audits, CI log triage, and Material synthesis without the 3-file scout cap.";
const PI_CHECK_CONTEXT: &str = "Read-only verification lane: stay strictly read-only, batch independent checks into minimal commands, and make no file edits. Report exact file/line evidence for each item. Stop and escalate if coordinates are missing or ambiguous.";

pub(crate) fn is_synced(name: &str) -> bool {
    matches!(name, PI_LIGHT | PI_CHECK | CODEX_SOL)
}

pub(crate) fn sync(db: &Connection) -> rusqlite::Result<()> {
    sync_pi(db)?;
    sync_pi_check(db)?;
    sync_codex_sol(db)?;
    sync_neon(db)
}

fn load_template(db: &Connection, name: &str) -> rusqlite::Result<Option<Template>> {
    let row: Option<String> = db
        .query_row("SELECT data FROM templates WHERE name=?", [name], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(row.and_then(|raw| serde_json::from_str::<Template>(&raw).ok()))
}

fn write_template(db: &Connection, tpl: &Template) -> rusqlite::Result<()> {
    let data = serde_json::to_string(tpl).expect("serialize template");
    db.execute(
        "UPDATE templates SET data=? WHERE id=?",
        [data, tpl.id.to_string()],
    )?;
    Ok(())
}

fn insert_template(db: &Connection, tpl: &Template) -> rusqlite::Result<()> {
    let data = serde_json::to_string(tpl).expect("serialize template");
    db.execute("INSERT INTO templates(data) VALUES (?)", [data])?;
    Ok(())
}

fn pi_provider_id(db: &Connection) -> rusqlite::Result<Option<ProviderId>> {
    if let Some(pid) = load_template(db, PI_LIGHT)?.and_then(|tpl| tpl.provider_id) {
        return Ok(Some(pid));
    }
    let raw: Option<String> = db
        .query_row(
            "SELECT id FROM providers WHERE json_extract(data,'$.harness')='pi' ORDER BY rowid LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw.and_then(|id| id.parse().ok()))
}

fn sync_neon(db: &Connection) -> rusqlite::Result<()> {
    let Some(mut tpl) = load_template(db, NEON)? else {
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
    write_template(db, &tpl)
}

fn sync_pi(db: &Connection) -> rusqlite::Result<()> {
    if let Some(mut tpl) = load_template(db, PI_LIGHT)? {
        if !tpl.builtin || tpl.tier == Tier::Micro {
            return Ok(());
        }
        tpl.tier = Tier::Micro;
        tpl.description = PI_LIGHT_DESC.into();
        tpl.updated_at = OffsetDateTime::now_utc();
        return write_template(db, &tpl);
    }
    let now = OffsetDateTime::now_utc();
    insert_template(
        db,
        &Template {
            id: TemplateId::new(),
            name: PI_LIGHT.into(),
            harness: HarnessKind::Pi,
            tier: Tier::Micro,
            model: "deepseek-flash".into(),
            effort: Effort::Low,
            description: PI_LIGHT_DESC.into(),
            context: String::new(),
            builtin: true,
            provider_id: None,
            created_at: now,
            updated_at: now,
        },
    )
}

fn sync_codex_sol(db: &Connection) -> rusqlite::Result<()> {
    if let Some(mut tpl) = load_template(db, CODEX_SOL)? {
        if !tpl.builtin {
            return Ok(());
        }
        let mut dirty = false;
        if tpl.tier != Tier::Standard {
            tpl.tier = Tier::Standard;
            dirty = true;
        }
        if tpl.effort != Effort::High {
            tpl.effort = Effort::High;
            dirty = true;
        }
        if tpl.description != CODEX_SOL_DESC {
            tpl.description = CODEX_SOL_DESC.into();
            dirty = true;
        }
        if !dirty {
            return Ok(());
        }
        tpl.updated_at = OffsetDateTime::now_utc();
        return write_template(db, &tpl);
    }
    let now = OffsetDateTime::now_utc();
    insert_template(
        db,
        &Template {
            id: TemplateId::new(),
            name: CODEX_SOL.into(),
            harness: HarnessKind::Codex,
            tier: Tier::Standard,
            model: "gpt-6.2-sol".into(),
            effort: Effort::High,
            description: CODEX_SOL_DESC.into(),
            context: String::new(),
            builtin: true,
            provider_id: None,
            created_at: now,
            updated_at: now,
        },
    )
}

fn sync_pi_check(db: &Connection) -> rusqlite::Result<()> {
    let inherited = pi_provider_id(db)?;
    if let Some(mut tpl) = load_template(db, PI_CHECK)? {
        if !tpl.builtin {
            return Ok(());
        }
        let mut dirty = false;
        if tpl.provider_id.is_none() && inherited.is_some() {
            tpl.provider_id = inherited;
            dirty = true;
        }
        if tpl.tier != Tier::Micro {
            tpl.tier = Tier::Micro;
            dirty = true;
        }
        if tpl.effort != Effort::Medium {
            tpl.effort = Effort::Medium;
            dirty = true;
        }
        if tpl.description != PI_CHECK_DESC {
            tpl.description = PI_CHECK_DESC.into();
            dirty = true;
        }
        if tpl.context != PI_CHECK_CONTEXT {
            tpl.context = PI_CHECK_CONTEXT.into();
            dirty = true;
        }
        if !dirty {
            return Ok(());
        }
        tpl.updated_at = OffsetDateTime::now_utc();
        return write_template(db, &tpl);
    }
    let now = OffsetDateTime::now_utc();
    insert_template(
        db,
        &Template {
            id: TemplateId::new(),
            name: PI_CHECK.into(),
            harness: HarnessKind::Pi,
            tier: Tier::Micro,
            model: "deepseek-flash".into(),
            effort: Effort::Medium,
            description: PI_CHECK_DESC.into(),
            context: PI_CHECK_CONTEXT.into(),
            builtin: true,
            provider_id: inherited,
            created_at: now,
            updated_at: now,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use workshop_core::{Provider, WireApi};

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

    #[test]
    fn sync_seeds_codex_sol_standard_idempotently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let sol = db.find_template(CODEX_SOL).unwrap().unwrap();
        assert_eq!(sol.harness, HarnessKind::Codex);
        assert_eq!(sol.model, "gpt-6.2-sol");
        assert_eq!(sol.effort, Effort::High);
        assert_eq!(sol.tier, Tier::Standard);
        assert!(sol.builtin);
        assert_eq!(sol.description, CODEX_SOL_DESC);
        drop(db);

        let reopened = Store::open(&path).unwrap();
        let again = reopened.find_template(CODEX_SOL).unwrap().unwrap();
        assert_eq!(again, sol);
    }

    #[test]
    fn sync_preserves_custom_templates_with_same_name() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let mut custom = db.find_template(CODEX_SOL).unwrap().unwrap();
        custom.builtin = false;
        custom.model = "custom-sol".into();
        custom.effort = Effort::Low;
        custom.description = "custom".into();
        db.update_template(&custom).unwrap();
        drop(db);

        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.find_template(CODEX_SOL).unwrap().unwrap(), custom);
    }

    #[test]
    fn sync_seeds_pi_check_and_inherits_provider() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state");
        let db = Store::open(&path).unwrap();
        let check = db.find_template(PI_CHECK).unwrap().unwrap();
        assert_eq!(check.harness, HarnessKind::Pi);
        assert_eq!(check.model, "deepseek-flash");
        assert_eq!(check.effort, Effort::Medium);
        assert_eq!(check.tier, Tier::Micro);
        assert!(check.builtin);
        assert_eq!(check.provider_id, None);
        assert!(check.context.contains("read-only"));

        let now = OffsetDateTime::now_utc();
        let pi_provider = Provider {
            id: ProviderId::new(),
            name: "pi-main".into(),
            harness: HarnessKind::Pi,
            base_url: "https://example.invalid/v1".into(),
            wire_api: WireApi::Responses,
            has_api_key: false,
            api_key_hint: String::new(),
            created_at: now,
            updated_at: now,
        };
        db.create_provider(&pi_provider).unwrap();
        drop(db);

        let with_provider = Store::open(&path).unwrap();
        let inherited = with_provider.find_template(PI_CHECK).unwrap().unwrap();
        assert_eq!(inherited.provider_id, Some(pi_provider.id));
        assert_eq!(inherited.id, check.id);

        let mut light = with_provider.find_template(PI_LIGHT).unwrap().unwrap();
        let light_provider = Provider {
            id: ProviderId::new(),
            name: "pi-light-src".into(),
            ..pi_provider.clone()
        };
        with_provider.create_provider(&light_provider).unwrap();
        light.provider_id = Some(light_provider.id);
        with_provider.update_template(&light).unwrap();
        let mut bare = inherited;
        bare.provider_id = None;
        with_provider.update_template(&bare).unwrap();
        drop(with_provider);

        let from_light = Store::open(&path).unwrap();
        assert_eq!(
            from_light
                .find_template(PI_CHECK)
                .unwrap()
                .unwrap()
                .provider_id,
            Some(light_provider.id)
        );
    }
}
