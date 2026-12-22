use crate::store::*;
use workshop_core::{Charter, Preferences};

impl Store {
    pub fn get_preferences(&self) -> Result<Preferences> {
        Ok(one(
            &self.0,
            "SELECT data FROM settings WHERE key='preferences'",
            [],
        )?
        .unwrap_or_default())
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('preferences',?)",
            [json(preferences)?],
        )?)
    }
}

impl Store {
    pub fn get_charter(&self) -> Result<Charter> {
        Ok(one(&self.0, "SELECT data FROM settings WHERE key='charter'", [])?.unwrap_or_default())
    }

    pub fn save_charter(&self, charter: &Charter) -> Result<()> {
        changed(self.0.execute(
            "INSERT OR REPLACE INTO settings(key,data) VALUES ('charter',?)",
            [json(charter)?],
        )?)
    }
}
