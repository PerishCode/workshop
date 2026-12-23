use super::{super::*, intake::toast_response};
use crate::bridge::channel::ack;
use crate::routes::board::vault as interact_vault;
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use workshop_channel::{
    ParsedIntakeAction, build_cancelled_card, build_submitted_card, format_deadline,
    sha256_full_digest, sha256_short_tag, validate_public_key,
};
use workshop_core::{
    ChannelIntake, IntakeFieldKind, IntakeStatus, InteractionStatus, REDACTED, SealedSecretSummary,
};
use zeroize::Zeroizing;

fn read_form_str(form: &Map<String, Value>, key: &str) -> String {
    match form.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub(super) async fn process_cancel(
    app: &App,
    intake: ChannelIntake,
    operator: &str,
    now: time::OffsetDateTime,
) -> Api<Response> {
    let updated = {
        let db = app.db.lock().await;
        let mut intake = intake;
        intake.status = IntakeStatus::Cancelled;
        intake.action_nonce.clear();
        intake.resolved_by_open_id = Some(operator.into());
        intake.updated_at = now;
        intake.resolved_at = Some(now);
        db.update_intake(&intake)?;
        if let Some(mut item) = db.get_interaction(intake.interaction_id)? {
            item.status = InteractionStatus::Cancelled;
            item.resolved_by = Some(format!("channel:{}:{operator}", intake.channel_id));
            item.updated_at = now;
            item.resolved_at = Some(now);
            db.update_interaction(&item)?;
            let _ = app.emit(
                &db,
                Some(item.source_group_id),
                EventPayload::InteractionChanged(item),
            );
        }
        intake
    };
    let card = build_cancelled_card(&updated.title);
    ack::intake::patch_intake_card(app, &updated, "cancelled", card.clone()).await;
    ack::intake::emit_intake_callback(
        app,
        &updated,
        "intake_cancelled",
        &format!("intake {} cancelled by operator", updated.id),
    )
    .await;
    Ok(toast_response(
        StatusCode::OK,
        "info",
        "已取消（未采集任何数据）",
        json!({
            "status": "cancelled",
            "intake": updated.sanitized(false),
            "card": {"type": "raw", "data": card}
        }),
    ))
}

struct Collected {
    non_secret_pairs: Vec<(String, String)>,
    redacted_values: Map<String, Value>,
    interaction_redacted: Map<String, Value>,
    plain_secrets: BTreeMap<String, Value>,
    digests: BTreeMap<String, String>,
    sealed_summaries: Vec<SealedSecretSummary>,
}

fn collect_fields(
    fields: &[workshop_core::IntakeFieldSpec],
    form_value: &Map<String, Value>,
    secret_expires_rfc: &str,
) -> std::result::Result<Collected, Response> {
    let mut out = Collected {
        non_secret_pairs: Vec::new(),
        redacted_values: Map::new(),
        interaction_redacted: Map::new(),
        plain_secrets: BTreeMap::new(),
        digests: BTreeMap::new(),
        sealed_summaries: Vec::new(),
    };
    for field in fields {
        let raw = Zeroizing::new(read_form_str(form_value, &field.key));
        if field.required && raw.is_empty() {
            return Err(toast_response(
                StatusCode::BAD_REQUEST,
                "error",
                &format!("必填项缺失：{}", field.label),
                json!({"error": format!("missing required field: {}", field.key)}),
            ));
        }
        if raw.is_empty() {
            continue;
        }
        if field.kind == IntakeFieldKind::Secret {
            let path = format!("$.{}", field.key);
            out.digests.insert(path.clone(), sha256_full_digest(&raw));
            out.sealed_summaries.push(SealedSecretSummary {
                key: field.key.clone(),
                sha256_prefix: sha256_short_tag(&raw),
                expires_at: secret_expires_rfc.into(),
                burned: false,
            });
            out.plain_secrets
                .insert(path, Value::String(raw.to_string()));
            out.interaction_redacted
                .insert(field.key.clone(), Value::String(REDACTED.into()));
            continue;
        }
        if field.kind == IntakeFieldKind::Select && !field.options.iter().any(|o| o == raw.as_str())
        {
            return Err(toast_response(
                StatusCode::BAD_REQUEST,
                "error",
                &format!("选项无效：{}", field.label),
                json!({"error": format!("invalid option for {}", field.key)}),
            ));
        }
        if field.kind == IntakeFieldKind::PublicKey
            && let Err(err) = validate_public_key(&raw)
        {
            return Err(toast_response(
                StatusCode::BAD_REQUEST,
                "error",
                "公钥格式无效，请检查为单行 SSH 公钥",
                json!({"error": err.to_string()}),
            ));
        }
        out.non_secret_pairs
            .push((field.label.clone(), raw.to_string()));
        out.redacted_values
            .insert(field.key.clone(), Value::String(raw.to_string()));
        out.interaction_redacted
            .insert(field.key.clone(), Value::String(raw.to_string()));
    }
    Ok(out)
}

pub(super) async fn process_submit(
    app: &App,
    channel_id: ChannelId,
    intake: ChannelIntake,
    parsed: &ParsedIntakeAction,
    operator: &str,
    now: time::OffsetDateTime,
) -> Api<Response> {
    let secret_expires = now + interact_vault::secret_ttl();
    let secret_expires_rfc = format_deadline(secret_expires);
    let mut out = match collect_fields(&intake.fields, &parsed.form_value, &secret_expires_rfc) {
        Ok(out) => out,
        Err(resp) => return Ok(resp),
    };
    let updated = {
        let db = app.db.lock().await;
        if !out.plain_secrets.is_empty() {
            let (ct, nonce) =
                interact_vault::seal(&app.config.dir, intake.interaction_id, &out.plain_secrets)?;
            db.put_interaction_secret(intake.interaction_id, &ct, &nonce, secret_expires)?;
        }
        let mut intake = intake;
        intake.status = IntakeStatus::Submitted;
        intake.action_nonce.clear();
        intake.resolved_by_open_id = Some(operator.into());
        intake.redacted_values = out.redacted_values;
        intake.sealed_secrets = out.sealed_summaries.clone();
        intake.updated_at = now;
        intake.resolved_at = Some(now);
        db.update_intake(&intake)?;
        if let Some(mut item) = db.get_interaction(intake.interaction_id)? {
            item.status = InteractionStatus::Resolved;
            item.resolved_by = Some(format!("channel:{channel_id}"));
            item.redacted_payload = Some(Value::Object(out.interaction_redacted));
            item.secret_digests = out.digests;
            item.secret_burned = false;
            item.updated_at = now;
            item.resolved_at = Some(now);
            db.update_interaction(&item)?;
            let _ = app.emit(
                &db,
                Some(item.source_group_id),
                EventPayload::InteractionChanged(item),
            );
        }
        intake
    };
    out.plain_secrets.clear();
    let card = build_submitted_card(&updated.title, &out.non_secret_pairs, &out.sealed_summaries);
    ack::intake::patch_intake_card(app, &updated, "submitted", card.clone()).await;
    let secret_keys: Vec<&str> = out
        .sealed_summaries
        .iter()
        .map(|s| s.key.as_str())
        .collect();
    let summary_fields: Vec<String> = out
        .non_secret_pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    let mut summary = format!(
        "intake {} submitted; interaction_id={}",
        updated.id, updated.interaction_id
    );
    if !summary_fields.is_empty() {
        summary.push_str(&format!("; fields: {}", summary_fields.join(", ")));
    }
    if !secret_keys.is_empty() {
        summary.push_str(&format!("; sealed_secrets: {}", secret_keys.join(", ")));
    }
    ack::intake::emit_intake_callback(app, &updated, "intake_submitted", &summary).await;
    Ok(toast_response(
        StatusCode::OK,
        "success",
        "已加密密封接收（单次使用后自动焚毁）",
        json!({
            "status": "submitted",
            "interaction_id": updated.interaction_id,
            "intake": updated.sanitized(false),
            "card": {"type": "raw", "data": card}
        }),
    ))
}
