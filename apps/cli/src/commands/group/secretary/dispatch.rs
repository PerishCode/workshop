use super::{Client, Result, Uuid, Value, duration_stamp, env, json, parse_duration};
use crate::commands::group::{resolve_group, resolve_text_or_material};
use std::path::Path;

const READONLY_TEMPLATES: &[&str] = &["pi-check", "pi-light", "codex-light", "agy-light"];

pub(super) struct Args<'a> {
    pub to: &'a str,
    pub summary: &'a str,
    pub body: Option<&'a str>,
    pub body_file: Option<&'a Path>,
    pub source_ingress: Option<Uuid>,
    pub from_material: &'a [String],
    pub trigger: &'a str,
    pub after: Option<&'a str>,
    pub auto_deliver: bool,
    pub review: bool,
    pub wake: bool,
    pub no_wake: bool,
    pub note: Option<&'a str>,
    pub preauthorized_reply: bool,
    pub reply_agent: Option<Uuid>,
    pub direct_readonly: bool,
    pub readonly_template: Option<&'a str>,
}

pub(super) async fn execute(c: &Client, args: Args<'_>) -> Result {
    validate_preauth(args.preauthorized_reply, args.source_ingress)?;
    validate_readonly(args.direct_readonly, args.readonly_template)?;
    let to = resolve_group(c, args.to).await?;
    let source = env::var("WORKSHOP_GROUP_ID")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(to);
    let first_material = args.from_material.first().map(String::as_str);
    let body =
        resolve_text_or_material(c, source, args.body, args.body_file, first_material, "body")
            .await?;
    if args.review && args.trigger == "immediate" {
        return Err("immediate dispatch cannot be held for review".into());
    }
    let material_ids = args
        .from_material
        .iter()
        .filter_map(|value| value.parse::<Uuid>().ok())
        .collect::<Vec<_>>();
    let mut value = json!({
        "target_group_id": to,
        "summary": args.summary,
        "body": body,
        "material_ids": material_ids,
        "trigger": args.trigger,
        "auto_deliver": args.auto_deliver || !args.review,
        "wake_target": args.wake || !args.no_wake
    });
    if let Some(v) = args.after {
        apply_after(&mut value, v);
    }
    if let Some(v) = args.note {
        value["note"] = json!(v);
    }
    if let Some(v) = args.source_ingress {
        value["source_ingress_id"] = json!(v);
    }
    if args.preauthorized_reply {
        value["preauthorized_reply"] = json!(true);
    }
    if let Some(v) = args.reply_agent {
        value["reply_agent_id"] = json!(v);
    }
    if args.direct_readonly {
        value["direct_readonly"] = json!(true);
    }
    if let Some(v) = args.readonly_template {
        value["readonly_template"] = json!(v.trim());
    }
    c.post("secretary/dispatches", value).await
}

fn apply_after(value: &mut Value, raw: &str) {
    if let Ok(secs) = parse_duration(raw) {
        value["deliver_after"] = json!(duration_stamp(secs));
    } else {
        value["deliver_after"] = json!(raw);
    }
}

fn validate_preauth(preauthorized_reply: bool, source_ingress: Option<Uuid>) -> Result<()> {
    if preauthorized_reply && source_ingress.is_none() {
        return Err("--preauthorized-reply requires --source-ingress".into());
    }
    Ok(())
}

fn validate_readonly(direct_readonly: bool, readonly_template: Option<&str>) -> Result<()> {
    let trimmed = readonly_template.map(str::trim).filter(|s| !s.is_empty());
    if !direct_readonly {
        if trimmed.is_some() {
            return Err("--readonly-template requires --direct-readonly".into());
        }
        return Ok(());
    }
    if let Some(tpl) = trimmed
        && !READONLY_TEMPLATES.contains(&tpl)
    {
        return Err(format!(
            "--readonly-template must be one of: {}",
            READONLY_TEMPLATES.join(", ")
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{validate_preauth, validate_readonly};

    #[test]
    fn dispatch_preauth_requires_source_ingress() {
        assert!(validate_preauth(true, None).is_err());
        assert!(validate_preauth(true, Some(uuid::Uuid::new_v4())).is_ok());
        assert!(validate_preauth(false, None).is_ok());
    }

    #[test]
    fn dispatch_readonly_validates_flag_and_templates() {
        assert!(validate_readonly(false, None).is_ok());
        assert!(validate_readonly(false, Some("pi-check")).is_err());
        assert!(validate_readonly(true, None).is_ok());
        assert!(validate_readonly(true, Some("pi-check")).is_ok());
        assert!(validate_readonly(true, Some("pi-light")).is_ok());
        assert!(validate_readonly(true, Some("codex-light")).is_ok());
        assert!(validate_readonly(true, Some("agy-light")).is_ok());
        assert!(validate_readonly(true, Some("agy-standard")).is_err());
        assert!(validate_readonly(true, Some("codex-standard")).is_err());
    }
}
