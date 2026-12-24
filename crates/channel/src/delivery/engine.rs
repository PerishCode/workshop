use super::{DeliveryCommand, DeliveryTransport, ImReadCommand, ImReader, TransportResult};
use crate::{ChannelError, Result, vault::PrivateFile};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use time::OffsetDateTime;
use tokio::sync::Mutex;
use uuid::Uuid;
use workshop_core::{DeliveryIntent, DeliveryOutcome, DeliveryReceipt, DeliveryStatus};

fn terminal(intent: &DeliveryIntent) -> bool {
    matches!(
        intent.outcome,
        DeliveryOutcome::Applied { .. } | DeliveryOutcome::FailedTerminal { .. }
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ReconcileAction {
    MarkApplied {
        external_message_id: String,
        #[serde(default)]
        summary: Option<String>,
    },
    MarkFailedTerminal {
        code: String,
        reason: String,
    },
    Cancel,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct JournalFile {
    intents: BTreeMap<String, DeliveryIntent>,
}

#[derive(Clone)]
pub struct DeliveryJournal {
    path: PathBuf,
    lock: Arc<Mutex<()>>,
}

impl DeliveryJournal {
    pub fn from_state_dir(state_dir: &Path) -> Self {
        Self::at_path(
            state_dir
                .join("secrets")
                .join("channel-delivery-journal.json"),
        )
    }

    pub fn at_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn get_by_key(&self, idempotency_key: &str) -> Result<Option<DeliveryIntent>> {
        let _guard = self.lock.lock().await;
        let data = self.load_unlocked()?;
        Ok(data.intents.get(idempotency_key).cloned())
    }

    pub async fn get_by_intent_id(&self, intent_id: &str) -> Result<Option<DeliveryIntent>> {
        let _guard = self.lock.lock().await;
        let data = self.load_unlocked()?;
        Ok(data
            .intents
            .values()
            .find(|i| i.intent_id == intent_id)
            .cloned())
    }

    pub async fn upsert(&self, intent: DeliveryIntent) -> Result<()> {
        let _guard = self.lock.lock().await;
        let mut data = self.load_unlocked()?;
        data.intents.insert(intent.idempotency_key.clone(), intent);
        self.save_unlocked(&data)
    }

    fn load_unlocked(&self) -> Result<JournalFile> {
        if !self.path.exists() {
            return Ok(JournalFile::default());
        }
        let raw = PrivateFile::new(&self.path).read()?;
        Ok(serde_json::from_slice(&raw)?)
    }

    fn save_unlocked(&self, data: &JournalFile) -> Result<()> {
        let mut retained = data.clone();
        let mut terminal = retained
            .intents
            .iter()
            .filter(|(_, intent)| terminal(intent))
            .map(|(key, intent)| (key.clone(), intent.updated_at))
            .collect::<Vec<_>>();
        if terminal.len() > 500 {
            terminal.sort_by_key(|(_, updated_at)| *updated_at);
            let remove = terminal.len() - 500;
            for (key, _) in terminal.into_iter().take(remove) {
                retained.intents.remove(&key);
            }
        }
        let bytes = serde_json::to_vec(&retained)?;
        PrivateFile::new(&self.path).write_atomic(&bytes)
    }
}

#[derive(Clone)]
pub struct DeliveryEngine {
    journal: DeliveryJournal,
    transport: Arc<dyn DeliveryTransport>,
    reader: Option<ImReader>,
    dispatch_lock: Arc<Mutex<()>>,
}

impl DeliveryEngine {
    pub fn new(journal: DeliveryJournal, transport: Arc<dyn DeliveryTransport>) -> Self {
        Self {
            journal,
            transport,
            reader: None,
            dispatch_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn with_reader(mut self, reader: ImReader) -> Self {
        self.reader = Some(reader);
        self
    }

    pub async fn read(&self, command: ImReadCommand) -> Result<serde_json::Value> {
        self.reader
            .as_ref()
            .ok_or_else(|| ChannelError::Protocol("read unavailable".into()))?
            .execute(&command)
            .await
    }

    pub fn journal(&self) -> &DeliveryJournal {
        &self.journal
    }

    pub async fn inspect(&self, idempotency_key: &str) -> Result<Option<DeliveryIntent>> {
        self.journal.get_by_key(idempotency_key).await
    }

    pub async fn dispatch(&self, command: &DeliveryCommand) -> Result<DeliveryIntent> {
        if let Err(reason) = super::cage::check_content(&command.action) {
            return Err(ChannelError::CapabilityDenied(reason));
        }
        if command.idempotency_key.trim().is_empty() {
            return Err(ChannelError::Protocol("idempotency_key required".into()));
        }
        let _guard = self.dispatch_lock.lock().await;
        if let Some(existing) = self.journal.get_by_key(&command.idempotency_key).await? {
            return self.handle_existing(existing).await;
        }
        let now = OffsetDateTime::now_utc();
        let intent_id = format!("di_{}", Uuid::now_v7());
        let intent = DeliveryIntent {
            intent_id: intent_id.clone(),
            idempotency_key: command.idempotency_key.clone(),
            channel_id: command.credential.channel_id,
            actor: command.credential.actor,
            target: command.action.target_label(),
            kind: command.action.kind_name().into(),
            outcome: DeliveryOutcome::Pending,
            receipt: None,
            created_at: now,
            updated_at: now,
        };
        self.journal.upsert(intent.clone()).await?;
        let transport_result = match self.transport.execute(command).await {
            Ok(result) => result,
            Err(ChannelError::CapabilityDenied(msg)) => {
                return self.record_capability_denied(intent, msg).await;
            }
            Err(err) => TransportResult::Unknown {
                reason: format!("dispatch error: {err}"),
            },
        };
        let finalized = finalize_intent(intent, transport_result);
        self.journal.upsert(finalized.clone()).await?;
        Ok(finalized)
    }

    async fn record_capability_denied(
        &self,
        mut intent: DeliveryIntent,
        msg: String,
    ) -> Result<DeliveryIntent> {
        intent.outcome = DeliveryOutcome::FailedTerminal {
            code: "capability_denied".into(),
            reason: msg.clone(),
        };
        intent.receipt = Some(build_receipt(
            &intent,
            DeliveryStatus::FailedTerminal,
            None,
            None,
            Some("capability_denied".into()),
            msg.clone(),
        ));
        intent.updated_at = OffsetDateTime::now_utc();
        self.journal.upsert(intent).await?;
        Err(ChannelError::CapabilityDenied(msg))
    }

    pub async fn reconcile(
        &self,
        intent_id: &str,
        resolution: ReconcileAction,
    ) -> Result<DeliveryIntent> {
        let _guard = self.dispatch_lock.lock().await;
        let mut intent = self
            .journal
            .get_by_intent_id(intent_id)
            .await?
            .ok_or_else(|| ChannelError::Protocol(format!("intent {intent_id} not found")))?;
        let next = apply_reconcile(&mut intent, resolution);
        let resolved = intent
            .outcome
            .clone()
            .reconcile_unknown(next)
            .map_err(ChannelError::Protocol)?;
        intent.outcome = resolved;
        intent.updated_at = OffsetDateTime::now_utc();
        self.journal.upsert(intent.clone()).await?;
        Ok(intent)
    }

    async fn handle_existing(&self, existing: DeliveryIntent) -> Result<DeliveryIntent> {
        match &existing.outcome {
            DeliveryOutcome::Unknown { intent_id, reason } => Err(ChannelError::UnknownOutcome {
                intent_id: intent_id.clone(),
                reason: reason.clone(),
            }),
            DeliveryOutcome::Pending => self.promote_interrupted(existing).await,
            DeliveryOutcome::Applied { .. }
            | DeliveryOutcome::FailedTerminal { .. }
            | DeliveryOutcome::Cancelled => Ok(existing),
        }
    }

    async fn promote_interrupted(&self, mut existing: DeliveryIntent) -> Result<DeliveryIntent> {
        let reason = "interrupted while pending; manual reconcile required".to_string();
        let intent_id = existing.intent_id.clone();
        existing.outcome = DeliveryOutcome::Unknown {
            reason: reason.clone(),
            intent_id: intent_id.clone(),
        };
        existing.receipt = Some(build_receipt(
            &existing,
            DeliveryStatus::Unknown,
            None,
            None,
            Some("interrupted_pending".into()),
            reason.clone(),
        ));
        existing.updated_at = OffsetDateTime::now_utc();
        self.journal.upsert(existing).await?;
        Err(ChannelError::UnknownOutcome { intent_id, reason })
    }
}

fn finalize_intent(mut intent: DeliveryIntent, result: TransportResult) -> DeliveryIntent {
    let now = OffsetDateTime::now_utc();
    match result {
        TransportResult::Applied {
            external_message_id,
            chat_id,
            summary,
        } => {
            let receipt = build_receipt(
                &intent,
                DeliveryStatus::Applied,
                Some(external_message_id.clone()),
                chat_id.clone(),
                None,
                summary,
            );
            intent.outcome = DeliveryOutcome::Applied {
                external_message_id,
                chat_id,
                receipt: receipt.clone(),
            };
            intent.receipt = Some(receipt);
        }
        TransportResult::FailedTerminal { code, reason } => {
            intent.receipt = Some(build_receipt(
                &intent,
                DeliveryStatus::FailedTerminal,
                None,
                None,
                Some(code.clone()),
                reason.clone(),
            ));
            intent.outcome = DeliveryOutcome::FailedTerminal { code, reason };
        }
        TransportResult::Unknown { reason } => {
            let intent_id = intent.intent_id.clone();
            intent.receipt = Some(build_receipt(
                &intent,
                DeliveryStatus::Unknown,
                None,
                None,
                Some("unknown".into()),
                reason.clone(),
            ));
            intent.outcome = DeliveryOutcome::Unknown { reason, intent_id };
        }
    }
    intent.updated_at = now;
    intent
}

fn apply_reconcile(intent: &mut DeliveryIntent, resolution: ReconcileAction) -> DeliveryOutcome {
    match resolution {
        ReconcileAction::MarkApplied {
            external_message_id,
            summary,
        } => {
            let msg = summary.unwrap_or_else(|| "reconciled applied".into());
            let receipt = build_receipt(
                intent,
                DeliveryStatus::Applied,
                Some(external_message_id.clone()),
                None,
                None,
                msg,
            );
            intent.receipt = Some(receipt.clone());
            DeliveryOutcome::Applied {
                external_message_id,
                chat_id: None,
                receipt,
            }
        }
        ReconcileAction::MarkFailedTerminal { code, reason } => {
            let receipt = build_receipt(
                intent,
                DeliveryStatus::FailedTerminal,
                None,
                None,
                Some(code.clone()),
                reason.clone(),
            );
            intent.receipt = Some(receipt);
            DeliveryOutcome::FailedTerminal { code, reason }
        }
        ReconcileAction::Cancel => {
            let receipt = build_receipt(
                intent,
                DeliveryStatus::Cancelled,
                None,
                None,
                None,
                "reconciled cancelled".into(),
            );
            intent.receipt = Some(receipt);
            DeliveryOutcome::Cancelled
        }
    }
}

fn build_receipt(
    intent: &DeliveryIntent,
    status: DeliveryStatus,
    external_message_id: Option<String>,
    chat_id: Option<String>,
    code: Option<String>,
    summary: String,
) -> DeliveryReceipt {
    DeliveryReceipt {
        channel_id: intent.channel_id,
        intent_id: intent.intent_id.clone(),
        idempotency_key: intent.idempotency_key.clone(),
        external_message_id,
        chat_id,
        target: intent.target.clone(),
        actor: intent.actor,
        status,
        code,
        summary,
        recorded_at: OffsetDateTime::now_utc(),
    }
}
