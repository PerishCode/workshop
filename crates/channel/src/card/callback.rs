use crate::{ChannelError, Result, auth::constant_eq};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use workshop_core::InteractionId;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallbackSignature {
    pub timestamp: String,
    pub nonce: String,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParsedCardAction {
    pub callback_id: String,
    pub interaction_id: InteractionId,
    pub action_nonce: String,
    pub operator_open_id: Option<String>,
    pub open_message_id: Option<String>,
    pub field: String,
    pub choice: Value,
    pub payload: Value,
}

pub fn verify_feishu_signature(
    encrypt_key: &str,
    sig: &CallbackSignature,
    raw_body: &[u8],
) -> Result<()> {
    let mut hasher = Sha256::new();
    hasher.update(sig.timestamp.as_bytes());
    hasher.update(sig.nonce.as_bytes());
    hasher.update(encrypt_key.as_bytes());
    hasher.update(raw_body);
    let computed = hex::encode(hasher.finalize());
    let expected = sig.signature.trim().to_ascii_lowercase();
    if !constant_eq(computed.as_bytes(), expected.as_bytes()) {
        return Err(ChannelError::Auth(
            "invalid feishu callback signature".into(),
        ));
    }
    Ok(())
}

pub fn parse_card_callback(payload: &Value, expected_nonce: &str) -> Result<ParsedCardAction> {
    if expected_nonce.trim().is_empty() {
        return Err(ChannelError::Auth("expected action nonce is empty".into()));
    }
    let root = payload.get("event").unwrap_or(payload);
    let action_val = root
        .pointer("/action/value")
        .ok_or_else(|| ChannelError::Protocol("missing action.value in card callback".into()))?;
    let action_nonce = action_val
        .get("action_nonce")
        .and_then(Value::as_str)
        .ok_or_else(|| ChannelError::Auth("missing action_nonce in card callback".into()))?;
    if !constant_eq(action_nonce.as_bytes(), expected_nonce.as_bytes()) {
        return Err(ChannelError::Auth("card action nonce mismatch".into()));
    }
    let id_raw = action_val
        .get("interaction_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ChannelError::Protocol("missing interaction_id".into()))?;
    let interaction_id = id_raw
        .parse::<InteractionId>()
        .map_err(|_| ChannelError::Protocol("invalid interaction_id".into()))?;
    let field = action_val
        .get("field")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("payload")
        .to_string();
    let choice = action_val
        .get("payload")
        .or_else(|| action_val.get("choice"))
        .cloned()
        .ok_or_else(|| ChannelError::Protocol("missing payload in card callback".into()))?;
    let mut map = Map::new();
    if action_val.get("payload").is_some() {
        if let Some(values) = choice.as_object() {
            map.extend(values.clone());
        } else {
            map.insert(field.clone(), choice.clone());
        }
    } else {
        map.insert(field.clone(), choice.clone());
    }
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
    Ok(ParsedCardAction {
        callback_id,
        interaction_id,
        action_nonce: action_nonce.into(),
        operator_open_id,
        open_message_id,
        field,
        choice,
        payload: Value::Object(map),
    })
}

pub fn verify_and_parse_callback(
    raw_body: &[u8],
    expected_nonce: &str,
    encrypt_key: Option<&str>,
    sig: Option<&CallbackSignature>,
) -> Result<ParsedCardAction> {
    if let Some(key) = encrypt_key {
        let sig =
            sig.ok_or_else(|| ChannelError::Auth("missing callback signature headers".into()))?;
        verify_feishu_signature(key, sig, raw_body)?;
    }
    let payload: Value = serde_json::from_slice(raw_body)?;
    parse_card_callback(&payload, expected_nonce)
}
