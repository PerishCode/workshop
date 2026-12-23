use super::plain::preview_summary;
use crate::{ChannelError, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use workshop_core::{
    Interaction, InteractionAction, InteractionId, InteractionPriority, is_secret_prop,
    secret_paths,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonStyle {
    Primary,
    Default,
    Danger,
}

impl ButtonStyle {
    fn as_feishu(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Default => "default",
            Self::Danger => "danger",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardOption {
    pub label: String,
    pub field: String,
    pub value: Value,
    pub style: ButtonStyle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeishuCard {
    pub schema: String,
    pub header: Value,
    pub body: Value,
}

pub fn markdown_card(title: Option<&str>, markdown: &str) -> Value {
    let mut card = json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default", "summary": {"content": preview_summary(markdown, 60)}},
        "body": {"elements": [{"tag": "markdown", "content": markdown}]}
    });
    if let Some(title) = title.map(str::trim).filter(|value| !value.is_empty()) {
        card["header"] = json!({"title": {"tag": "plain_text", "content": title}});
    }
    card
}

impl FeishuCard {
    pub fn to_value(&self) -> Result<Value> {
        Ok(serde_json::to_value(self)?)
    }
}

pub fn assert_non_secret_schema(schema: &Value) -> Result<()> {
    let paths = secret_paths(schema);
    if !paths.is_empty() {
        let joined = paths
            .into_iter()
            .map(|p| p.join("."))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(ChannelError::SecretProjectionForbidden(format!(
            "secret fields cannot be projected onto Feishu cards: {joined}"
        )));
    }
    let mut deep = Vec::new();
    scan_secret_nodes(schema, "$", &mut deep);
    if !deep.is_empty() {
        return Err(ChannelError::SecretProjectionForbidden(format!(
            "secret fields cannot be projected onto Feishu cards: {}",
            deep.join(", ")
        )));
    }
    Ok(())
}

fn scan_secret_nodes(node: &Value, path: &str, found: &mut Vec<String>) {
    if is_secret_prop(node) {
        found.push(path.to_string());
        return;
    }
    if let Some(obj) = node.as_object() {
        for (key, value) in obj {
            scan_secret_nodes(value, &format!("{path}.{key}"), found);
        }
    } else if let Some(arr) = node.as_array() {
        for (idx, value) in arr.iter().enumerate() {
            scan_secret_nodes(value, &format!("{path}[{idx}]"), found);
        }
    }
}

pub fn build_interaction_card(interaction: &Interaction, action_nonce: &str) -> Result<FeishuCard> {
    if action_nonce.trim().is_empty() {
        return Err(ChannelError::Protocol("action_nonce required".into()));
    }
    if matches!(
        interaction.action,
        Some(InteractionAction::OnboardChannel { .. } | InteractionAction::OnboardProvider { .. })
    ) {
        return Err(ChannelError::SecretProjectionForbidden(
            "secret onboarding interactions cannot be projected onto Feishu cards".into(),
        ));
    }
    assert_non_secret_schema(&interaction.schema)?;
    let options = extract_options(&interaction.schema);
    let template = match interaction.priority {
        InteractionPriority::Critical => "red",
        InteractionPriority::High => "orange",
        InteractionPriority::Normal => "blue",
    };
    build_card_inner(
        interaction.id,
        &interaction.title,
        &interaction.facts,
        &options,
        action_nonce,
        template,
    )
}

pub fn build_custom_card(
    interaction_id: InteractionId,
    title: &str,
    facts: &[String],
    options: &[CardOption],
    action_nonce: &str,
) -> Result<FeishuCard> {
    if action_nonce.trim().is_empty() {
        return Err(ChannelError::Protocol("action_nonce required".into()));
    }
    build_card_inner(interaction_id, title, facts, options, action_nonce, "blue")
}

fn build_card_inner(
    interaction_id: InteractionId,
    title: &str,
    facts: &[String],
    options: &[CardOption],
    action_nonce: &str,
    template: &str,
) -> Result<FeishuCard> {
    let mut elements = Vec::new();
    if !facts.is_empty() {
        let lines = facts
            .iter()
            .map(|f| format!("- {f}"))
            .collect::<Vec<_>>()
            .join("\n");
        elements.push(json!({
            "tag": "markdown",
            "content": lines
        }));
    }
    elements.push(json!({
        "tag": "markdown",
        "content": format!("`interaction_id`: `{interaction_id}`")
    }));
    for opt in options {
        elements.push(json!({
            "tag": "button",
            "text": {
                "tag": "plain_text",
                "content": opt.label
            },
            "type": opt.style.as_feishu(),
            "behaviors": [{"type": "callback", "value": {
                "interaction_id": interaction_id.to_string(),
                "action_nonce": action_nonce,
                "field": opt.field,
                "choice": opt.value
            }}]
        }));
    }
    Ok(FeishuCard {
        schema: "2.0".into(),
        header: json!({
            "title": {
                "tag": "plain_text",
                "content": title
            },
            "template": template
        }),
        body: json!({
            "elements": elements
        }),
    })
}

fn extract_options(schema: &Value) -> Vec<CardOption> {
    let Some(props) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, prop) in props {
        collect_prop_options(name, prop, &mut out);
    }
    out
}

fn collect_prop_options(name: &str, prop: &Value, out: &mut Vec<CardOption>) {
    if let Some(one_of) = prop.get("oneOf").and_then(Value::as_array) {
        for (idx, item) in one_of.iter().enumerate() {
            let Some(val) = item.get("const") else {
                continue;
            };
            let label = item
                .get("title")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_else(|| value_label(val));
            let style = option_style(idx);
            out.push(CardOption {
                label,
                field: name.into(),
                value: val.clone(),
                style,
            });
        }
        return;
    }
    if let Some(variants) = prop.get("enum").and_then(Value::as_array) {
        for (idx, val) in variants.iter().enumerate() {
            let style = option_style(idx);
            out.push(CardOption {
                label: value_label(val),
                field: name.into(),
                value: val.clone(),
                style,
            });
        }
        return;
    }
    if prop.get("type").and_then(Value::as_str) == Some("boolean") {
        out.push(CardOption {
            label: "Approve".into(),
            field: name.into(),
            value: Value::Bool(true),
            style: ButtonStyle::Primary,
        });
        out.push(CardOption {
            label: "Reject".into(),
            field: name.into(),
            value: Value::Bool(false),
            style: ButtonStyle::Danger,
        });
    }
}

fn option_style(idx: usize) -> ButtonStyle {
    if idx == 0 {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Default
    }
}

fn value_label(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}
