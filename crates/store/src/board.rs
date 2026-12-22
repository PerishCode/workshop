use crate::store::*;
use rusqlite::params;
use workshop_core::*;

impl Store {
    pub fn append_post(&mut self, mut post: Post) -> Result<Post> {
        self.atomic(|db| {
            post.seq = db.query_row(
                "SELECT coalesce(max(seq),0)+1 FROM posts WHERE group_id=?",
                [post.group_id.to_string()],
                |r| r.get(0),
            )?;
            db.execute("INSERT INTO posts(data) VALUES (?)", [json(&post)?])?;
            Ok(post)
        })
    }

    pub fn list_posts(&self, id: GroupId, since: i64) -> Result<Vec<Post>> {
        many(
            &self.0,
            "SELECT data FROM posts WHERE group_id=? AND seq>? ORDER BY seq",
            params![id.to_string(), since],
        )
    }

    pub fn upsert_cursor(&self, cursor: &Cursor) -> Result<()> {
        self.0.execute(
            "INSERT INTO cursors(data) VALUES (?)
             ON CONFLICT(agent_id) DO UPDATE SET data=excluded.data
             WHERE json_extract(excluded.data,'$.last_seq')>=json_extract(cursors.data,'$.last_seq')",
            [json(cursor)?],
        )?;
        Ok(())
    }

    pub fn get_cursor(&self, id: AgentId) -> Result<Option<Cursor>> {
        one(
            &self.0,
            "SELECT data FROM cursors WHERE agent_id=?",
            [id.to_string()],
        )
    }

    pub fn list_cursors(&self, id: GroupId) -> Result<Vec<Cursor>> {
        many(
            &self.0,
            "SELECT c.data FROM cursors c JOIN agents a ON c.agent_id=a.id WHERE a.group_id=? ORDER BY c.rowid",
            [id.to_string()],
        )
    }

    pub fn create_material(&mut self, mut item: Material) -> Result<Material> {
        self.atomic(|db| {
            item.version = db.query_row(
                "SELECT coalesce(max(version),0)+1 FROM materials WHERE group_id=? AND name=?",
                params![item.group_id.to_string(), item.name],
                |r| r.get(0),
            )?;
            db.execute("INSERT INTO materials(data) VALUES (?)", [json(&item)?])?;
            Ok(item)
        })
    }

    pub fn get_material(&self, id: MaterialId) -> Result<Option<Material>> {
        one(
            &self.0,
            "SELECT data FROM materials WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn list_materials(&self, id: GroupId) -> Result<Vec<Material>> {
        many(
            &self.0,
            "SELECT data FROM materials WHERE group_id=? ORDER BY name,version",
            [id.to_string()],
        )
    }

    pub fn get_feedback_config(&self) -> Result<FeedbackConfig> {
        Ok(one(
            &self.0,
            "SELECT data FROM settings WHERE key='feedback'",
            [],
        )?
        .unwrap_or_default())
    }

    pub fn save_feedback_config(&self, cfg: &FeedbackConfig) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('feedback',?)",
            [json(cfg)?],
        )?)
    }

    pub fn create_signal(&self, item: &Signal) -> Result<()> {
        changed(
            self.0
                .execute("INSERT INTO signals(data) VALUES (?)", [json(item)?])?,
        )
    }

    pub fn get_signal(&self, id: SignalId) -> Result<Option<Signal>> {
        one(
            &self.0,
            "SELECT data FROM signals WHERE id=?",
            [id.to_string()],
        )
    }

    pub fn update_signal(&self, item: &Signal) -> Result<()> {
        changed(self.0.execute(
            "UPDATE signals SET data=? WHERE id=?",
            params![json(item)?, item.id.to_string()],
        )?)
    }

    pub fn list_signals(
        &self,
        status: Option<SignalStatus>,
        kind: Option<SignalKind>,
        limit: usize,
    ) -> Result<Vec<Signal>> {
        let cap = limit.clamp(1, 200) as i64;
        match (status, kind) {
            (Some(s), Some(k)) => many(
                &self.0,
                "SELECT data FROM signals WHERE status=? AND kind=? ORDER BY rowid DESC LIMIT ?",
                params![s.as_str(), k.as_str(), cap],
            ),
            (Some(s), None) => many(
                &self.0,
                "SELECT data FROM signals WHERE status=? ORDER BY rowid DESC LIMIT ?",
                params![s.as_str(), cap],
            ),
            (None, Some(k)) => many(
                &self.0,
                "SELECT data FROM signals WHERE kind=? ORDER BY rowid DESC LIMIT ?",
                params![k.as_str(), cap],
            ),
            (None, None) => many(
                &self.0,
                "SELECT data FROM signals ORDER BY rowid DESC LIMIT ?",
                params![cap],
            ),
        }
    }

    pub fn has_open_signals(&self) -> Result<bool> {
        let exists: i64 = self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM signals WHERE status='open')",
            [],
            |r| r.get(0),
        )?;
        Ok(exists != 0)
    }
}
