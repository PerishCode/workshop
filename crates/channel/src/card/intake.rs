use super::plain::preview_summary;
use crate::{ChannelError, Result};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use workshop_core::{
    ChannelIntake, IntakeFieldKind, IntakeFieldSpec, IntakeId, IntakeStatus, SealedSecretSummary,
    TimeoutPolicy,
};

pub const INTAKE_TTL_DEFAULT: u64 = 900;
pub const INTAKE_TTL_MIN: u64 = 60;
pub const INTAKE_TTL_MAX: u64 = 3600;
pub const INTAKE_SUBMIT_LABEL: &str = "提交并密封";
pub const INTAKE_CANCEL_LABEL: &str = "取消";
pub const INTAKE_SUBMITTED_BANNER: &str = "✓ 已加密密封接收（单次使用后自动焚毁）";
pub const INTAKE_CANCELLED_BANNER: &str = "已取消（未采集任何数据）";
pub const INTAKE_EXPIRED_BANNER: &str = "已超时失效（表单已销毁）";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntakeOp {
    Submit,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParsedIntakeAction {
    pub callback_id: String,
    pub intake_id: IntakeId,
    pub op: IntakeOp,
    pub nonce: String,
    pub operator_open_id: Option<String>,
    pub open_message_id: Option<String>,
    pub form_value: Map<String, Value>,
}

fn proto(msg: impl Into<String>) -> ChannelError {
    ChannelError::Protocol(msg.into())
}

pub fn sha256_full_digest(v: &str) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(v.as_bytes())))
}

pub fn sha256_short_tag(v: &str) -> String {
    format!("sha256:{}", &hex::encode(Sha256::digest(v.as_bytes()))[..8])
}

pub fn is_valid_field_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn parse_field_spec(raw: &str) -> Result<IntakeFieldSpec> {
    let parts: Vec<&str> = raw.split(':').collect();
    if !(3..=4).contains(&parts.len()) {
        return Err(proto(format!("invalid field spec: {raw}")));
    }
    let key = parts[0].trim();
    if !is_valid_field_key(key) {
        return Err(proto(format!("invalid field key: {key}")));
    }
    let (kind, options) = parse_field_kind(parts[1].trim())?;
    let label = parts[2].trim();
    if label.is_empty() {
        return Err(proto(format!("field label required: {key}")));
    }
    let required = match parts.get(3).map(|s| s.trim()) {
        None | Some("") | Some("optional") => false,
        Some("required") => true,
        Some(other) => return Err(proto(format!("invalid field modifier: {other}"))),
    };
    Ok(IntakeFieldSpec {
        key: key.into(),
        kind,
        label: label.into(),
        required,
        options,
    })
}

fn parse_field_kind(raw: &str) -> Result<(IntakeFieldKind, Vec<String>)> {
    if let Some(inner) = raw
        .strip_prefix("select(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let options: Vec<String> = inner
            .split('|')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        if options.is_empty() {
            return Err(proto("select field requires at least one option"));
        }
        return Ok((IntakeFieldKind::Select, options));
    }
    match raw {
        "text" => Ok((IntakeFieldKind::Text, Vec::new())),
        "secret" => Ok((IntakeFieldKind::Secret, Vec::new())),
        "public_key" => Ok((IntakeFieldKind::PublicKey, Vec::new())),
        "select" => Ok((IntakeFieldKind::Select, Vec::new())),
        _ => Err(proto(format!("unsupported intake field kind: {raw}"))),
    }
}

pub fn validate_field_specs(fields: &[IntakeFieldSpec]) -> Result<()> {
    if fields.is_empty() || fields.len() > 6 {
        return Err(proto("intake requires between 1 and 6 fields"));
    }
    let mut seen = std::collections::HashSet::new();
    for field in fields {
        if !is_valid_field_key(&field.key) || !seen.insert(field.key.as_str()) {
            return Err(proto(format!(
                "invalid or duplicate field key: {}",
                field.key
            )));
        }
        if field.label.trim().is_empty() {
            return Err(proto(format!("field label required: {}", field.key)));
        }
        if field.kind == IntakeFieldKind::Select && field.options.is_empty() {
            return Err(proto(format!(
                "select field requires options: {}",
                field.key
            )));
        }
    }
    Ok(())
}

pub fn validate_public_key(raw: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['\n', '\r']) {
        return Err(proto("public_key must be a single-line SSH public key"));
    }
    let mut parts = trimmed.split_whitespace();
    let algo = parts.next().unwrap_or_default();
    let key_b64 = parts.next().unwrap_or_default();
    let allowed = matches!(algo, "ssh-ed25519" | "ssh-rsa")
        || algo.starts_with("ecdsa-sha2-")
        || algo.starts_with("sk-ssh-")
        || algo.starts_with("sk-ecdsa-sha2-");
    if !allowed {
        return Err(proto(format!(
            "unsupported SSH public key algorithm: {algo}"
        )));
    }
    if key_b64.len() < 16 || B64.decode(key_b64).is_err() {
        return Err(proto("invalid SSH public key body"));
    }
    Ok(())
}

pub fn intake_json_schema(fields: &[IntakeFieldSpec]) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in fields {
        let mut prop = json!({"type": "string", "title": field.label});
        if field.kind == IntakeFieldKind::Secret {
            prop["writeOnly"] = json!(true);
            prop["format"] = json!("secret");
        } else if field.kind == IntakeFieldKind::Select {
            prop["enum"] = json!(field.options);
        }
        properties.insert(field.key.clone(), prop);
        if field.required {
            required.push(json!(field.key));
        }
    }
    let mut schema = json!({"type": "object", "properties": properties});
    if !required.is_empty() {
        schema["required"] = Value::Array(required);
    }
    schema
}

fn frame(title: &str, template: &str, summary: &str, elements: Vec<Value>) -> Value {
    json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default", "summary": {"content": preview_summary(summary, 60)}},
        "header": {"title": {"tag": "plain_text", "content": title}, "template": template},
        "body": {"elements": elements}
    })
}

fn plain(content: impl Into<String>) -> Value {
    json!({"tag": "plain_text", "content": content.into()})
}

fn field_element(field: &IntakeFieldSpec) -> Value {
    let label = if field.required {
        format!("{} *", field.label)
    } else {
        field.label.clone()
    };
    if field.kind == IntakeFieldKind::Select {
        let options: Vec<Value> = field
            .options
            .iter()
            .map(|opt| json!({"text": plain(opt), "value": opt}))
            .collect();
        return json!({"tag": "select_static", "name": field.key, "required": field.required, "placeholder": plain(label), "options": options});
    }
    let (input_type, hint) = match field.kind {
        IntakeFieldKind::Secret => (
            "password",
            "加密直写保险箱，不落聊天记录或模型上下文".to_string(),
        ),
        IntakeFieldKind::PublicKey => (
            "text",
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI...".to_string(),
        ),
        _ => ("text", format!("输入 {}", field.label)),
    };
    json!({"tag": "input", "name": field.key, "input_type": input_type, "required": field.required, "label": plain(label), "placeholder": plain(hint)})
}

pub fn format_deadline(at: OffsetDateTime) -> String {
    at.to_offset(UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

pub fn build_intake_card(intake: &ChannelIntake) -> Value {
    let deadline = format_deadline(intake.expires_at);
    let mut elements = Vec::new();
    if let Some(summary) = intake.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        elements.push(json!({"tag": "markdown", "content": summary}));
    }
    elements.push(json!({"tag": "markdown", "content": format!("**截止时间 (expires_at)**：`{deadline}` · 超时后自动销毁表单，不可恢复")}));
    if intake
        .fields
        .iter()
        .any(|f| f.kind == IntakeFieldKind::Secret)
    {
        elements.push(json!({"tag": "markdown", "content": "<font color='grey'>敏感字段经加密直写保险箱，单次消费后自动焚毁，不会出现在聊天记录或模型上下文。</font>"}));
    }
    let mut form_elements: Vec<Value> = intake.fields.iter().map(field_element).collect();
    let iid = intake.id.to_string();
    form_elements.push(json!({
        "tag": "button", "name": "intake_submit", "type": "primary", "form_action_type": "submit",
        "text": plain(INTAKE_SUBMIT_LABEL),
        "behaviors": [{"type": "callback", "value": {"intake_id": iid, "op": "submit", "nonce": intake.action_nonce}}]
    }));
    elements.push(json!({"tag": "form", "name": "intake_form", "elements": form_elements}));
    elements.push(json!({
        "tag": "button", "name": "intake_cancel", "type": "danger",
        "text": plain(INTAKE_CANCEL_LABEL),
        "behaviors": [{"type": "callback", "value": {"intake_id": iid, "op": "cancel", "nonce": intake.action_nonce}}]
    }));
    frame(&intake.title, "indigo", &intake.title, elements)
}

pub fn callback_ack_data() -> String {
    base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        json!({"toast": {"type": "info", "content": "已收到，正在处理..."}}).to_string(),
    )
}

pub fn build_submitted_card(
    title: &str,
    non_secret: &[(String, String)],
    sealed: &[SealedSecretSummary],
) -> Value {
    let mut lines = vec![format!("**{INTAKE_SUBMITTED_BANNER}**")];
    for (label, value) in non_secret {
        lines.push(format!("- **{label}**: `{value}`"));
    }
    for item in sealed {
        lines.push(format!(
            "- **{}**: `[SEALED · {}…]`",
            item.key, item.sha256_prefix
        ));
    }
    frame(
        title,
        "green",
        INTAKE_SUBMITTED_BANNER,
        vec![json!({"tag": "markdown", "content": lines.join("\n")})],
    )
}

pub fn build_cancelled_card(title: &str) -> Value {
    frame(
        title,
        "grey",
        INTAKE_CANCELLED_BANNER,
        vec![json!({"tag": "markdown", "content": format!("**{INTAKE_CANCELLED_BANNER}**")})],
    )
}

pub fn build_expired_card(title: &str) -> Value {
    frame(
        title,
        "grey",
        INTAKE_EXPIRED_BANNER,
        vec![json!({"tag": "markdown", "content": format!("**{INTAKE_EXPIRED_BANNER}**")})],
    )
}

pub fn render_intake_template(data: &Value) -> Result<Value> {
    let title = data
        .get("title")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| proto("intake template title required"))?;
    let raw_fields = data
        .get("fields")
        .and_then(Value::as_array)
        .ok_or_else(|| proto("intake template fields required"))?;
    let mut fields = Vec::with_capacity(raw_fields.len());
    for entry in raw_fields {
        match entry.as_str() {
            Some(spec) => fields.push(parse_field_spec(spec)?),
            None => fields.push(serde_json::from_value::<IntakeFieldSpec>(entry.clone())?),
        }
    }
    validate_field_specs(&fields)?;
    let now = OffsetDateTime::now_utc();
    let ttl_secs = data
        .get("ttl_secs")
        .and_then(Value::as_u64)
        .unwrap_or(INTAKE_TTL_DEFAULT);
    let expires_at = data
        .get("expires_at")
        .and_then(Value::as_str)
        .and_then(|s| OffsetDateTime::parse(s, &Rfc3339).ok())
        .unwrap_or_else(|| now + time::Duration::seconds(ttl_secs as i64));
    let get_str = |k: &str, d: &str| data.get(k).and_then(Value::as_str).unwrap_or(d).to_string();
    let intake = ChannelIntake {
        id: data
            .get("intake_id")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
            .unwrap_or_default(),
        channel_id: Default::default(),
        interaction_id: Default::default(),
        consumer_group_id: data
            .get("consumer_group_id")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok()),
        chat_id: get_str("chat_id", "oc_sample"),
        target_open_id: get_str("target_open_id", "ou_alice"),
        title: title.into(),
        summary: data
            .get("summary")
            .and_then(Value::as_str)
            .map(String::from),
        fields,
        ttl_secs,
        expires_at,
        on_timeout: TimeoutPolicy::Expire,
        status: IntakeStatus::Pending,
        action_nonce: get_str("nonce", "preview_nonce"),
        message_id: None,
        source_ingress_id: None,
        overwrite_ingress_id: None,
        notify_agent: None,
        resolved_by_open_id: None,
        redacted_values: Map::new(),
        sealed_secrets: Vec::new(),
        created_at: now,
        updated_at: now,
        resolved_at: None,
    };
    Ok(build_intake_card(&intake))
}

pub fn parse_intake_callback(payload: &Value) -> Result<ParsedIntakeAction> {
    let root = payload.get("event").unwrap_or(payload);
    let action_val = root
        .pointer("/action/value")
        .ok_or_else(|| proto("missing action.value in intake callback"))?;
    let intake_id = action_val
        .get("intake_id")
        .and_then(Value::as_str)
        .ok_or_else(|| proto("missing intake_id"))?
        .parse::<IntakeId>()
        .map_err(|_| proto("invalid intake_id"))?;
    let op = match action_val.get("op").and_then(Value::as_str) {
        Some("submit") => IntakeOp::Submit,
        Some("cancel") => IntakeOp::Cancel,
        _ => return Err(proto("invalid intake op")),
    };
    let nonce = action_val
        .get("nonce")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ChannelError::Auth("missing intake nonce".into()))?
        .to_string();
    let callback_id = root
        .get("callback_id")
        .or_else(|| payload.pointer("/header/event_id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let operator_open_id = root
        .pointer("/operator/open_id")
        .and_then(Value::as_str)
        .map(String::from);
    let open_message_id = root
        .pointer("/context/open_message_id")
        .or_else(|| root.get("open_message_id"))
        .and_then(Value::as_str)
        .map(String::from);
    let form_value = root
        .pointer("/action/form_value")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    Ok(ParsedIntakeAction {
        callback_id,
        intake_id,
        op,
        nonce,
        operator_open_id,
        open_message_id,
        form_value,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intake_card_specs_schema_and_templates() {
        let secret = parse_field_spec("token:secret:SERVICE_TOKEN:required").unwrap();
        let sel = parse_field_spec("env:select(staging|prod):Environment:required").unwrap();
        assert!(secret.kind == IntakeFieldKind::Secret && sel.options == vec!["staging", "prod"]);
        assert!(
            parse_field_spec("bad key:text:L").is_err()
                && parse_field_spec("s:select():L").is_err()
        );
        let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIexampleSyntheticKeyData alice";
        assert!(validate_public_key(key).is_ok() && validate_public_key("bad\nkey").is_err());
        let schema = intake_json_schema(&[secret, sel]);
        assert!(
            schema["properties"]["token"]["writeOnly"] == true
                && schema["properties"]["env"]["enum"] == json!(["staging", "prod"])
        );
        let spec = json!({"title": "Provision", "fields": ["token:secret:SERVICE_TOKEN:required", "env:select(staging|prod):Env:required"], "nonce": "n1"});
        let card = render_intake_template(&spec).unwrap();
        let body = card["body"]["elements"].as_array().unwrap();
        let cancel = body
            .iter()
            .find(|e| e["tag"] == "button" && e["behaviors"][0]["value"]["op"] == "cancel")
            .unwrap();
        assert!(
            card["schema"] == "2.0"
                && card.get("header").is_some()
                && card["body"].get("header").is_none()
        );
        assert!(
            card.to_string().contains("expires_at")
                && cancel["text"]["content"] == INTAKE_CANCEL_LABEL
                && cancel.get("value").is_none()
        );
        assert!(
            body.iter()
                .any(|e| e["tag"] == "form" && e["name"] == "intake_form")
        );
        let sealed = [SealedSecretSummary {
            key: "token".into(),
            sha256_prefix: sha256_short_tag("x"),
            expires_at: "2026-12-23T00:00:00Z".into(),
            burned: false,
        }];
        let sub = build_submitted_card("P", &[("Env".into(), "prod".into())], &sealed).to_string();
        assert!(sub.contains(INTAKE_SUBMITTED_BANNER) && sub.contains("SEALED · sha256:"));
        assert!(
            build_cancelled_card("P")
                .to_string()
                .contains(INTAKE_CANCELLED_BANNER)
        );
        assert!(
            build_expired_card("P")
                .to_string()
                .contains(INTAKE_EXPIRED_BANNER)
        );
        let iid = IntakeId::new();
        let raw = json!({"event": {"operator": {"open_id": "ou_alice"}, "action": {"value": {"intake_id": iid, "op": "submit", "nonce": "n1"}, "form_value": {"token": "v"}}}});
        let p = parse_intake_callback(&raw).unwrap();
        assert!(
            p.intake_id == iid
                && p.op == IntakeOp::Submit
                && p.operator_open_id.as_deref() == Some("ou_alice")
                && p.form_value["token"] == "v"
        );
    }
}
