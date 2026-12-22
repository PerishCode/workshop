use crate::store::*;
use rusqlite::{Connection, params};
use std::collections::HashSet;
use time::OffsetDateTime;
use workshop_core::*;

fn seed_repos(db: &Connection, group_id: GroupId) -> Result<Vec<ProjectRepo>> {
    let agents: Vec<Agent> = many(
        db,
        "SELECT data FROM agents WHERE group_id=? ORDER BY rowid",
        [group_id.to_string()],
    )?;
    let mut repos = Vec::new();
    let mut seen_paths = HashSet::new();
    let mut seen_aliases = HashSet::new();
    for agent in agents {
        let Some(root) = agent.repo_root else {
            continue;
        };
        if !seen_paths.insert(root.clone()) {
            continue;
        }
        let base = root
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("repo")
            .to_string();
        let mut alias = base.clone();
        let mut idx = 2usize;
        while !seen_aliases.insert(alias.clone()) {
            alias = format!("{base}-{idx}");
            idx += 1;
        }
        let default_branch = agent
            .base_branch
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "main".into());
        repos.push(ProjectRepo {
            alias,
            repo_root: root,
            default_branch,
        });
    }
    Ok(repos)
}

impl Store {
    pub fn get_project(&self, group_id: GroupId) -> Result<Option<Project>> {
        one(
            &self.0,
            "SELECT data FROM projects WHERE group_id=?",
            [group_id.to_string()],
        )
    }

    pub fn ensure_project(&mut self, group_id: GroupId) -> Result<Project> {
        self.atomic(|db| {
            if let Some(existing) = one::<Project>(
                db,
                "SELECT data FROM projects WHERE group_id=?",
                [group_id.to_string()],
            )? {
                return Ok(existing);
            }
            let group: Group = one(
                db,
                "SELECT data FROM groups WHERE id=?",
                [group_id.to_string()],
            )?
            .ok_or(Error::Conflict)?;
            let now = OffsetDateTime::now_utc();
            let project = Project {
                id: ProjectId::new(),
                group_id,
                title: group.title,
                summary: group.goal.unwrap_or_default(),
                repos: seed_repos(db, group_id)?,
                created_at: now,
                updated_at: now,
            };
            changed(db.execute("INSERT INTO projects(data) VALUES (?)", [json(&project)?])?)?;
            Ok(project)
        })
    }

    pub fn update_project(&self, item: &Project) -> Result<()> {
        changed(self.0.execute(
            "UPDATE projects SET data=? WHERE id=? AND group_id=?",
            params![json(item)?, item.id.to_string(), item.group_id.to_string()],
        )?)
    }

    pub fn list_items(&self, group_id: GroupId) -> Result<Vec<Item>> {
        many(
            &self.0,
            "SELECT data FROM items WHERE group_id=? ORDER BY rowid",
            [group_id.to_string()],
        )
    }

    pub fn get_item(&self, id: ItemId) -> Result<Option<Item>> {
        one(
            &self.0,
            "SELECT data FROM items WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn find_item_by_key(&self, group_id: GroupId, key: &str) -> Result<Option<Item>> {
        one(
            &self.0,
            "SELECT data FROM items WHERE group_id=? AND lower(key)=lower(?)",
            params![group_id.to_string(), key],
        )
    }

    pub fn create_item(&mut self, mut item: Item) -> Result<Item> {
        self.atomic(|db| {
            let seq: i64 = db.query_row(
                "UPDATE projects SET seq=seq+1 WHERE id=? AND group_id=? RETURNING seq",
                params![item.project_id.to_string(), item.group_id.to_string()],
                |r| r.get(0),
            )?;
            item.key = format!("P-{seq}");
            changed(db.execute("INSERT INTO items(data) VALUES (?)", [json(&item)?])?)?;
            Ok(item)
        })
    }

    pub fn update_item(&self, item: &Item) -> Result<()> {
        changed(self.0.execute(
            "UPDATE items SET data=? WHERE id=? AND group_id=?",
            params![json(item)?, item.id.to_string(), item.group_id.to_string()],
        )?)
    }

    pub fn delete_item(&mut self, group_id: GroupId, id: ItemId) -> Result<Vec<Checkout>> {
        self.atomic(|db| {
            let affected = Self::detach_checkouts(db, group_id, id)?;
            changed(db.execute(
                "DELETE FROM items WHERE id=? AND group_id=?",
                params![id.to_string(), group_id.to_string()],
            )?)?;
            Ok(affected)
        })
    }

    fn detach_checkouts(
        db: &Connection,
        group_id: GroupId,
        item_id: ItemId,
    ) -> Result<Vec<Checkout>> {
        let mut affected: Vec<Checkout> = many(
            db,
            "SELECT data FROM checkouts WHERE group_id=? AND item_id=?",
            params![group_id.to_string(), item_id.to_string()],
        )?;
        let now = OffsetDateTime::now_utc();
        for checkout in &mut affected {
            checkout.item_id = None;
            checkout.updated_at = now;
            let payload = json(checkout)?;
            let cid = checkout.id.to_string();
            let gid = group_id.to_string();
            changed(db.execute(
                "UPDATE checkouts SET data=? WHERE id=? AND group_id=?",
                params![payload, cid, gid],
            )?)?;
        }
        Ok(affected)
    }

    pub fn list_checkouts(&self, group_id: GroupId) -> Result<Vec<Checkout>> {
        many(
            &self.0,
            "SELECT data FROM checkouts WHERE group_id=? ORDER BY rowid",
            [group_id.to_string()],
        )
    }

    pub fn get_checkout(&self, id: CheckoutId) -> Result<Option<Checkout>> {
        one(
            &self.0,
            "SELECT data FROM checkouts WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn create_checkout(&self, item: &Checkout) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO checkouts(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn update_checkout(&self, item: &Checkout) -> Result<()> {
        changed(self.0.execute(
            "UPDATE checkouts SET data=? WHERE id=? AND group_id=?",
            params![json(item)?, item.id.to_string(), item.group_id.to_string()],
        )?)
    }
}
