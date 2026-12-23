use super::*;

pub(super) fn progress_body(ingress: &str, label: &str, eta: &Option<String>) -> Value {
    let mut body = json!({
        "ingress_id": ingress,
        "label": label,
    });
    if let Some(value) = eta.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        body["eta"] = json!(value);
    }
    body
}

pub(super) async fn execute_progress(
    c: &Client,
    channel: &Option<String>,
    ingress: &str,
    label: &str,
    eta: &Option<String>,
) -> Result {
    let body = progress_body(ingress, label, eta);
    let path = match channel.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(raw) => {
            let target = Target {
                target: Some(raw.to_string()),
                channel: None,
            };
            let id = resolve_target(c, &target).await?;
            format!("channels/{id}/im/progress")
        }
        None => "channels/im/progress".to_string(),
    };
    c.post(&path, body).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_with_and_without_channel() {
        let id = "11111111-1111-4111-8111-111111111111";
        crate::Cli::try_parse_from([
            "workshop",
            "channel",
            "im",
            "progress",
            "--ingress",
            id,
            "--label",
            "正在核查日志",
        ])
        .unwrap();
        crate::Cli::try_parse_from([
            "workshop",
            "channel",
            "im",
            "progress",
            "--ingress",
            id,
            "--label",
            "正在复核配置",
            "--eta",
            "2~3 分钟",
            "--channel",
            "ops",
        ])
        .unwrap();
        let body = progress_body(id, "正在核查日志", &Some("2~3 分钟".into()));
        assert_eq!(body["ingress_id"], id);
        assert_eq!(body["label"], "正在核查日志");
        assert_eq!(body["eta"], "2~3 分钟");
        assert!(
            progress_body(id, "正在核查日志", &None)
                .get("eta")
                .is_none()
        );
    }
}
