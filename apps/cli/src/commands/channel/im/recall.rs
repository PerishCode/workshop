use super::*;

pub(crate) async fn execute(
    c: &Client,
    target: &Target,
    message_id: &str,
    fallback_archive: bool,
    idempotency_key: &Option<String>,
) -> Result<Value> {
    let id = resolve_target(c, target).await?;
    c.post(
        &format!("channels/{id}/im/recall"),
        json!({
            "message_id": message_id,
            "idempotency_key": idempotency_key.clone().unwrap_or_else(|| format!("recall:{message_id}")),
            "fallback_archive": fallback_archive,
            "actor_kind": "bot"
        }),
    )
    .await
}
