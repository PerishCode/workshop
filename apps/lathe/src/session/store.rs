use crate::types::{HarnessError, Message};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub ts: String,
    pub message: Message,
}

impl Entry {
    pub fn new(message: Message) -> Self {
        Self {
            id: Uuid::now_v7().to_string(),
            ts: now_rfc3339(),
            message,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compaction {
    pub id: String,
    pub ts: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_from_entry_id: Option<String>,
    pub pre_tokens: u64,
    pub post_tokens: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record {
    Meta {
        #[serde(default = "new_id")]
        id: String,
        #[serde(default = "now_rfc3339")]
        ts: String,
        session_id: String,
        model: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        forked_from: Option<String>,
    },
    Message {
        #[serde(default = "new_id")]
        id: String,
        #[serde(default = "now_rfc3339")]
        ts: String,
        message: Message,
    },
    Compaction {
        id: String,
        ts: String,
        summary: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kept_from_entry_id: Option<String>,
        pre_tokens: u64,
        post_tokens: u64,
    },
}

fn new_id() -> String {
    Uuid::now_v7().to_string()
}

pub fn now_rfc3339() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_else(|_| "1970-01-01T00:00:00Z".into())
}

#[derive(Clone, Debug)]
pub struct SessionStore {
    path: PathBuf,
}

fn set_mode(path: &Path, mode: u32) -> Result<(), HarnessError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

impl SessionStore {
    pub fn open(
        sessions_dir: &Path,
        model: &str,
        thread_ref: Option<&str>,
        fork_from: Option<&str>,
    ) -> Result<(Self, Vec<Entry>), HarnessError> {
        fs::create_dir_all(sessions_dir)?;
        set_mode(sessions_dir, 0o700)?;
        if let Some(existing) = thread_ref.map(str::trim).filter(|s| !s.is_empty()) {
            let path = PathBuf::from(existing);
            if path.is_file() {
                let store = Self { path };
                let entries = store.load_entries()?;
                return Ok((store, entries));
            }
        }
        let target = sessions_dir.join(format!("{}.jsonl", Uuid::now_v7()));
        if let Some(source) = fork_from.map(str::trim).filter(|s| !s.is_empty()) {
            let src = Path::new(source);
            if src.is_file() {
                return Self::fork_from(src, &target, source, model);
            }
        }
        let store = Self { path: target };
        store.append(&Record::Meta {
            id: new_id(),
            ts: now_rfc3339(),
            session_id: store.session_id(),
            model: model.to_string(),
            forked_from: None,
        })?;
        Ok((store, Vec::new()))
    }

    fn fork_from(
        src: &Path,
        target: &Path,
        source: &str,
        model: &str,
    ) -> Result<(Self, Vec<Entry>), HarnessError> {
        fs::copy(src, target)?;
        set_mode(target, 0o600)?;
        let store = Self {
            path: target.to_path_buf(),
        };
        store.append(&Record::Meta {
            id: new_id(),
            ts: now_rfc3339(),
            session_id: store.session_id(),
            model: model.to_string(),
            forked_from: Some(source.to_string()),
        })?;
        let entries = store.load_entries()?;
        Ok((store, entries))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn thread_ref(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }

    pub fn session_id(&self) -> String {
        self.path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.thread_ref())
    }

    pub fn append(&self, record: &Record) -> Result<(), HarnessError> {
        let mut line = serde_json::to_vec(record)
            .map_err(|err| HarnessError::Protocol(format!("session encode: {err}")))?;
        line.push(b'\n');
        let created = !self.path.exists();
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        file.write_all(&line)?;
        file.flush()?;
        if created {
            set_mode(&self.path, 0o600)?;
        }
        Ok(())
    }

    pub fn append_entry(&self, entry: &Entry) -> Result<(), HarnessError> {
        self.append(&Record::Message {
            id: entry.id.clone(),
            ts: entry.ts.clone(),
            message: entry.message.clone(),
        })
    }

    pub fn append_message(&self, message: &Message) -> Result<Entry, HarnessError> {
        let entry = Entry::new(message.clone());
        self.append_entry(&entry)?;
        Ok(entry)
    }

    pub fn append_compaction(&self, checkpoint: &Compaction) -> Result<(), HarnessError> {
        self.append(&Record::Compaction {
            id: checkpoint.id.clone(),
            ts: checkpoint.ts.clone(),
            summary: checkpoint.summary.clone(),
            kept_from_entry_id: checkpoint.kept_from_entry_id.clone(),
            pre_tokens: checkpoint.pre_tokens,
            post_tokens: checkpoint.post_tokens,
        })
    }

    pub fn load_records(&self) -> Result<Vec<Record>, HarnessError> {
        let file = fs::File::open(&self.path)?;
        let reader = BufReader::new(file);
        let mut out = Vec::new();
        for line in reader.lines() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(record) = serde_json::from_str::<Record>(trimmed) {
                out.push(record);
            }
        }
        Ok(out)
    }

    pub fn load_entries(&self) -> Result<Vec<Entry>, HarnessError> {
        Ok(reconstruct(&self.load_records()?))
    }

    pub fn load_messages(&self) -> Result<Vec<Message>, HarnessError> {
        Ok(self
            .load_entries()?
            .into_iter()
            .map(|e| e.message)
            .collect())
    }
}

pub fn reconstruct(records: &[Record]) -> Vec<Entry> {
    let mut latest: Option<(usize, &str, &str, &str, Option<&str>)> = None;
    for (idx, record) in records.iter().enumerate() {
        if let Record::Compaction {
            id,
            ts,
            summary,
            kept_from_entry_id,
            ..
        } = record
        {
            latest = Some((idx, id, ts, summary, kept_from_entry_id.as_deref()));
        }
    }
    let Some((comp_idx, comp_id, comp_ts, summary, kept_from)) = latest else {
        return collect_messages(records);
    };
    let mut active = vec![Entry {
        id: comp_id.to_string(),
        ts: comp_ts.to_string(),
        message: Message::user(summary.to_string()),
    }];
    if let Some(target_id) = kept_from {
        extend_from_target(&mut active, &records[..comp_idx], target_id);
    }
    active.extend(collect_messages(&records[comp_idx + 1..]));
    active
}

fn extend_from_target(active: &mut Vec<Entry>, records: &[Record], target_id: &str) {
    let mut matched = false;
    for record in records {
        let Record::Message { id, ts, message } = record else {
            continue;
        };
        if id == target_id {
            matched = true;
        }
        if matched {
            active.push(Entry {
                id: id.clone(),
                ts: ts.clone(),
                message: message.clone(),
            });
        }
    }
}

fn collect_messages(records: &[Record]) -> Vec<Entry> {
    records
        .iter()
        .filter_map(|record| match record {
            Record::Message { id, ts, message } => Some(Entry {
                id: id.clone(),
                ts: ts.clone(),
                message: message.clone(),
            }),
            _ => None,
        })
        .collect()
}
