use super::plain::{append_card_footer, preview_summary};
use crate::{ChannelError, Result};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardTemplate {
    Digest,
    Decision,
    Diagnosis,
    Status,
    Intake,
}

impl std::str::FromStr for CardTemplate {
    type Err = ChannelError;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "digest" => Ok(Self::Digest),
            "decision" => Ok(Self::Decision),
            "diagnosis" => Ok(Self::Diagnosis),
            "status" => Ok(Self::Status),
            "intake" => Ok(Self::Intake),
            _ => Err(ChannelError::Protocol(format!(
                "unknown card template: {value}"
            ))),
        }
    }
}

pub fn render_card_template(kind: &str, data: &Value) -> Result<Value> {
    let mut card = match kind.parse()? {
        CardTemplate::Digest => digest(data),
        CardTemplate::Decision => decision(data),
        CardTemplate::Diagnosis => diagnosis(data),
        CardTemplate::Status => status(data),
        CardTemplate::Intake => super::intake::render_intake_template(data),
    }?;
    if let Some(footer) = data
        .get("footer")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
    {
        append_card_footer(&mut card, footer);
    }
    Ok(card)
}

fn text<'a>(data: &'a Value, key: &str) -> Result<&'a str> {
    data.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ChannelError::Protocol(format!("card template field required: {key}")))
}

fn array<'a>(data: &'a Value, key: &str) -> Result<&'a Vec<Value>> {
    data.get(key)
        .and_then(Value::as_array)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ChannelError::Protocol(format!("card template array required: {key}")))
}

fn frame(title: &str, template: &str, elements: Vec<Value>) -> Value {
    json!({
        "schema": "2.0",
        "config": {"update_multi": true, "width_mode": "default", "summary": {"content": preview_summary(elements.first().and_then(|v| v.get("content")).and_then(Value::as_str).unwrap_or(title), 60)}},
        "header": {"title": {"tag": "plain_text", "content": title}, "template": template},
        "body": {"elements": elements}
    })
}

fn markdown(content: impl Into<String>) -> Value {
    json!({"tag": "markdown", "content": content.into()})
}

fn panel(content: &str) -> Value {
    json!({"tag":"collapsible_panel","expanded":false,"padding":"0px","header":{"width":"auto_when_fold","icon_position":"follow_text","icon_expanded_angle":-180,"title":{"tag":"markdown","content":"<font color='grey'>Details</font>"},"icon":{"tag":"standard_icon","token":"down-small-ccm_outlined","color":"grey","size":"14px 14px"}},"elements":[{"tag":"markdown","content":content}]})
}

fn digest(data: &Value) -> Result<Value> {
    let title = text(data, "title")?;
    let items = array(data, "items")?;
    let mut elements = Vec::new();
    if let Some(summary) = data.get("summary").and_then(Value::as_str) {
        if !summary.trim().is_empty() {
            elements.push(markdown(summary));
        }
    }
    for item in items {
        let status = item
            .get("status")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("digest item status required".into()))?;
        let item_title = item
            .get("title")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("digest item title required".into()))?;
        let summary = item
            .get("summary")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("digest item summary required".into()))?;
        elements.push(markdown(format!("**{status}  {item_title}**\n{summary}")));
    }
    if let Some(details) = data
        .get("details")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
    {
        elements.push(panel(details));
    }
    Ok(frame(
        title,
        if items.iter().all(|v| v["status"] == "ready") {
            "green"
        } else {
            "blue"
        },
        elements,
    ))
}

fn decision(data: &Value) -> Result<Value> {
    let title = text(data, "title")?;
    let context = text(data, "context")?;
    let options = array(data, "options")?;
    let mut elements = vec![markdown(context)];
    for option in options {
        let label = option
            .get("label")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("decision option label required".into()))?;
        let name = option
            .get("title")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("decision option title required".into()))?;
        let summary = option
            .get("summary")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("decision option summary required".into()))?;
        let mark = option
            .get("recommended")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let risk = option
            .get("risk")
            .and_then(Value::as_str)
            .map(|v| format!("\nRisk: {v}"))
            .unwrap_or_default();
        elements.push(markdown(format!(
            "**{}{}**\n{}{}",
            if mark { "Recommended · " } else { "" },
            label,
            name,
            risk
        )));
        elements.push(markdown(summary));
    }
    if let Some(hint) = data
        .get("reply_hint")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
    {
        elements.push(markdown(format!("Reply: {hint}")));
    }
    Ok(frame(title, "orange", elements))
}

fn diagnosis(data: &Value) -> Result<Value> {
    let title = text(data, "title")?;
    let verdict = text(data, "verdict")?;
    let cause = text(data, "root_cause")?;
    let plan = text(data, "action_plan")?;
    let mut elements = vec![
        markdown(format!("**Verdict**\n{verdict}")),
        markdown(format!("**Root Cause**\n{cause}")),
        markdown(format!("**Action Plan**\n{plan}")),
    ];
    if let Some(evidence) = data
        .get("evidence")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
    {
        elements.push(panel(evidence));
    }
    Ok(frame(title, "red", elements))
}

fn status(data: &Value) -> Result<Value> {
    let title = text(data, "title")?;
    let stage = text(data, "stage")?;
    let stages = array(data, "stages")?;
    let heading = data
        .get("heading")
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .unwrap_or("当前进度");
    let mut meta = Vec::new();
    if let Some(eta) = data
        .get("eta")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        meta.push(format!("预计耗时：{eta}"));
    }
    if let Some(updated) = data
        .get("updated_at")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        meta.push(format!("{updated} 更新"));
    }
    let mut header = format!("**{heading}**\n{stage}");
    if !meta.is_empty() {
        header.push_str(&format!(" · {}", meta.join(" · ")));
    }
    if let Some(subtitle) = data
        .get("subtitle")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        header.push_str(&format!("\n{subtitle}"));
    }
    let mut elements = vec![markdown(header)];
    for item in stages {
        let label = item
            .get("label")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("status stage label required".into()))?;
        let state = item
            .get("state")
            .and_then(Value::as_str)
            .ok_or_else(|| ChannelError::Protocol("status stage state required".into()))?;
        if !matches!(state, "done" | "active" | "pending" | "failed") {
            return Err(ChannelError::Protocol(format!(
                "invalid status stage state: {state}"
            )));
        }
        let icon = match state {
            "done" => "✓",
            "active" => "●",
            "failed" => "!",
            _ => "○",
        };
        let at = item
            .get("at")
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .map(|v| format!(" · {v}"))
            .unwrap_or_default();
        let detail = item
            .get("detail")
            .and_then(Value::as_str)
            .filter(|v| !v.trim().is_empty())
            .map(|v| format!("\n{v}"))
            .unwrap_or_default();
        elements.push(markdown(format!("{icon} **{label}**{at}{detail}")));
    }
    Ok(frame(title, "turquoise", elements))
}
