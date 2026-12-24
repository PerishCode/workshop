use crate::App;
use serde_json::{Value, json};
use time::OffsetDateTime;
use workshop_core::{ChannelId, DeliveryIntent, DeliveryOutcome, DeliveryStatus};

pub(super) fn is_open_id_target(receive_id_type: Option<&str>, receive_id: &str) -> bool {
    let target = receive_id.trim();
    !target.is_empty() && (receive_id_type == Some("open_id") || target.starts_with("ou_"))
}

pub(super) fn applied_ids(intent: &DeliveryIntent) -> (Option<&str>, Option<&str>) {
    match &intent.outcome {
        DeliveryOutcome::Applied {
            external_message_id,
            chat_id,
            receipt,
        } => (
            Some(external_message_id.as_str()).filter(|s| !s.is_empty()),
            chat_id
                .as_deref()
                .or(receipt.chat_id.as_deref())
                .filter(|s| !s.is_empty()),
        ),
        _ => (
            intent
                .receipt
                .as_ref()
                .and_then(|r| r.external_message_id.as_deref()),
            intent.receipt.as_ref().and_then(|r| r.chat_id.as_deref()),
        ),
    }
}

pub(super) async fn update_record(
    app: &App,
    cid: ChannelId,
    key: &str,
    status: Option<DeliveryStatus>,
    intent_id: Option<&str>,
    ext_id: Option<&str>,
    chat_id: Option<&str>,
) {
    let db = app.db.lock().await;
    let Ok(Some(mut row)) = db.get_channel_delivery_by_key(cid, key) else {
        return;
    };
    if let Some(s) = status {
        row.status = s;
    }
    if let Some(obj) = row.data.as_object_mut() {
        if let Some(id) = intent_id {
            obj.insert("intent_id".into(), json!(id));
        }
        if let Some(ext) = ext_id {
            obj.insert("external_message_id".into(), json!(ext));
        }
        if let Some(oc) = chat_id.filter(|s| !s.is_empty()) {
            let missing = obj
                .get("chat_id")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty);
            if missing {
                obj.insert("chat_id".into(), json!(oc));
            }
        }
    }
    row.updated_at = OffsetDateTime::now_utc();
    let _ = db.update_channel_delivery(&row);
    crate::bridge::alert::channel::on_delivery_updated(&db, cid, &row);
    if status == Some(DeliveryStatus::Applied)
        && let Some(oc) = chat_id.filter(|s| !s.is_empty())
        && let Some(receive_id) = row
            .data
            .get("receive_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        && is_open_id_target(
            row.data.get("receive_id_type").and_then(Value::as_str),
            receive_id,
        )
    {
        let _ = db.backfill_p2p_outbound_chat(cid, receive_id, oc);
    }
}
