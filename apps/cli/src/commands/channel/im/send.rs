use super::*;

fn template_source(data: &Option<String>, file: &Option<String>) -> Result<String> {
    data.clone()
        .or_else(|| file.as_ref().and_then(|path| fs::read_to_string(path).ok()))
        .ok_or_else(|| "--template-data or --template-data-file required".into())
}

fn deliver_body(
    idempotency_key: &str,
    action: Value,
    footer: &Option<String>,
    raw_text: bool,
    preserve_periods: Option<bool>,
    overwrite_ingress: &Option<String>,
) -> Value {
    let mut body = json!({"idempotency_key":idempotency_key,"raw_text":raw_text,"action":action});
    if let Some(value) = footer {
        body["footer"] = json!(value);
    }
    if let Some(value) = preserve_periods {
        body["preserve_periods"] = json!(value);
    }
    if let Some(value) = overwrite_ingress {
        body["overwrite_ingress"] = json!(value);
    }
    body
}

fn card_source(card: &Option<String>, card_file: &Option<String>) -> Result<String> {
    card.clone()
        .or_else(|| {
            card_file
                .as_ref()
                .and_then(|path| fs::read_to_string(path).ok())
        })
        .ok_or_else(|| "--card or --card-file required".into())
}

fn patch_card_body(
    message_id: &str,
    card: &Option<String>,
    card_file: &Option<String>,
    card_template: &Option<String>,
    template_data: &Option<String>,
    template_data_file: &Option<String>,
    footer: &Option<String>,
    preserve_periods: bool,
    idempotency_key: &str,
) -> Result<Value> {
    let value = if let Some(kind) = card_template {
        let source = template_source(template_data, template_data_file).map_err(
            |_| "--template-data or --template-data-file required when --card-template is set",
        )?;
        workshop_channel::render_card_template(kind, &serde_json::from_str(&source)?)?
    } else {
        let raw = card_source(card, card_file)?;
        serde_json::from_str(&raw)?
    };
    let mut body = json!({"idempotency_key":idempotency_key,"raw_text":false,"preserve_periods":preserve_periods,"action":{"action":"patch_card","message_id":message_id,"card":value}});
    if let Some(value) = footer {
        body["footer"] = json!(value);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_builds_card_without_text_fallback() {
        let (kind, raw) = message_body(
            &Some("**Hello**".into()),
            &None,
            &Some("Update".into()),
            &None,
            &None,
            &None,
            &None,
            &None,
            &None,
        )
        .unwrap();
        assert_eq!(kind, "interactive");
        let parsed: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["schema"], "2.0");
        assert_eq!(parsed["header"]["title"]["content"], "Update");
        assert!(parsed["body"].get("header").is_none());
    }

    #[test]
    fn parses_hyphen_title_and_update_conflicts() {
        crate::Cli::try_parse_from([
            "workshop",
            "channel",
            "onboard",
            "ops",
            "--title",
            "- Connect Feishu",
        ])
        .unwrap();
        assert!(
            crate::Cli::try_parse_from([
                "workshop",
                "channel",
                "route",
                "update",
                "ops",
                "--route",
                "11111111-1111-4111-8111-111111111111",
                "--chat-id",
                "oc_1",
                "--clear-chat-ids"
            ])
            .is_err()
        );
    }

    #[test]
    fn patch_card_template_builds_deliver_payload() {
        let data = r#"{"title":"T","items":[{"status":"ready","title":"A","summary":"S"}]}"#;
        crate::Cli::try_parse_from([
            "workshop",
            "channel",
            "im",
            "patch-card",
            "ops",
            "--message-id",
            "om_1",
            "--card-template",
            "digest",
            "--template-data",
            data,
            "--footer",
            "note",
        ])
        .unwrap();
        let body = patch_card_body(
            "om_1",
            &None,
            &None,
            &Some("digest".into()),
            &Some(data.into()),
            &None,
            &Some("note".into()),
            false,
            "key",
        )
        .unwrap();
        assert_eq!(body["footer"], "note");
        assert_eq!(body["action"]["card"]["schema"], "2.0");
        assert_eq!(body["action"]["card"]["header"]["title"]["content"], "T");
        assert!(
            patch_card_body(
                "om_1",
                &None,
                &None,
                &Some("digest".into()),
                &None,
                &None,
                &None,
                false,
                "key"
            )
            .unwrap_err()
            .to_string()
            .contains("when --card-template is set")
        );
    }

    #[test]
    fn deliver_payload_forwards_overwrite_ingress() {
        let id = "11111111-1111-4111-8111-111111111111";
        crate::Cli::try_parse_from([
            "workshop",
            "channel",
            "im",
            "send",
            "ops",
            "--chat-id",
            "oc_1",
            "--markdown",
            "hi",
            "--overwrite-ingress",
            id,
        ])
        .unwrap();
        crate::Cli::try_parse_from([
            "workshop",
            "channel",
            "im",
            "reply",
            "ops",
            "--message-id",
            "om_1",
            "--text",
            "ok",
            "--overwrite-ingress",
            id,
        ])
        .unwrap();
        let body = deliver_body(
            "key",
            json!({"action":"send_message"}),
            &None,
            false,
            None,
            &Some(id.into()),
        );
        assert_eq!(body["overwrite_ingress"], id);
        assert!(
            deliver_body(
                "key",
                json!({"action":"send_message"}),
                &None,
                false,
                None,
                &None
            )
            .get("overwrite_ingress")
            .is_none()
        );
    }
}

pub async fn execute(c: &Client, cmd: &Im) -> Result {
    match cmd {
        Im::Send {
            target,
            receive_id_type,
            receive_id,
            chat_id,
            open_id,
            text,
            msg_type,
            content,
            markdown,
            markdown_file,
            title,
            card_template,
            template_data,
            template_data_file,
            idempotency_key,
            overwrite_ingress,
            footer,
            raw_text,
            preserve_periods,
        } => {
            let id = resolve_target(c, target).await?;
            let (receive_id_type, receive_id) =
                receive_target(chat_id, open_id, receive_id_type, receive_id)?;
            let (mt, ct) = message_body(
                markdown,
                markdown_file,
                title,
                text,
                msg_type,
                content,
                card_template,
                template_data,
                template_data_file,
            )?;
            c.post(&format!("channels/{id}/deliver"), deliver_body(&key(idempotency_key), json!({"action":"send_message","receive_id_type":receive_id_type,"receive_id":receive_id,"msg_type":mt,"content":ct}), footer, *raw_text, *preserve_periods, overwrite_ingress)).await
        }
        Im::Reply {
            target,
            message_id,
            text,
            msg_type,
            content,
            markdown,
            markdown_file,
            title,
            card_template,
            template_data,
            template_data_file,
            reply_in_thread,
            idempotency_key,
            overwrite_ingress,
            footer,
            raw_text,
            preserve_periods,
        } => {
            let id = resolve_target(c, target).await?;
            let (mt, ct) = message_body(
                markdown,
                markdown_file,
                title,
                text,
                msg_type,
                content,
                card_template,
                template_data,
                template_data_file,
            )?;
            c.post(&format!("channels/{id}/deliver"), deliver_body(&key(idempotency_key), json!({"action":"reply_message","message_id":message_id,"msg_type":mt,"content":ct,"reply_in_thread":reply_in_thread}), footer, *raw_text, *preserve_periods, overwrite_ingress)).await
        }
        Im::Edit {
            target,
            message_id,
            text,
            msg_type,
            content,
            markdown,
            markdown_file,
            title,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let (mt, ct) = message_body(
                markdown,
                markdown_file,
                title,
                text,
                msg_type,
                content,
                &None,
                &None,
                &None,
            )?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"edit_message","message_id":message_id,"msg_type":mt,"content":ct}})).await
        }
        Im::React {
            target,
            message_id,
            emoji_type,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"add_reaction","message_id":message_id,"emoji_type":emoji_type}})).await
        }
        Im::Unreact {
            target,
            message_id,
            reaction_id,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"delete_reaction","message_id":message_id,"reaction_id":reaction_id}})).await
        }
        Im::Recall {
            target,
            message_id,
            fallback_archive,
            idempotency_key,
        } => recall::execute(c, target, message_id, *fallback_archive, idempotency_key).await,
        Im::Messages {
            target,
            container_type,
            container_id,
            page_token,
            page_size,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(&format!("channels/{id}/im/read"),json!({"query":{"action":"list_messages","container_id_type":container_type,"container_id":container_id,"page_token":page_token,"page_size":page_size}})).await
        }
        Im::Message { target, message_id } => {
            let id = resolve_target(c, target).await?;
            c.post(
                &format!("channels/{id}/im/read"),
                json!({"query":{"action":"get_message","message_id":message_id}}),
            )
            .await
        }
        Im::Chats {
            target,
            page_token,
            page_size,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(
                &format!("channels/{id}/im/read"),
                json!({"query":{"action":"list_chats","page_token":page_token,"page_size":page_size}}),
            )
            .await
        }
        Im::Download {
            target,
            message_id,
            file_key,
            resource_type,
            out,
        } => {
            let id = resolve_target(c, target).await?;
            let v=c.post(&format!("channels/{id}/im/read"),json!({"query":{"action":"download_resource","message_id":message_id,"file_key":file_key,"resource_type":resource_type}})).await?;
            if let Some(path) = out {
                let data = v["data"]["data_base64"].as_str().ok_or("missing data")?;
                write_download(path, data)?;
            }
            Ok(v)
        }
        Im::PatchCard {
            target,
            message_id,
            card,
            card_file,
            card_template,
            template_data,
            template_data_file,
            footer,
            preserve_periods,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let body = patch_card_body(
                message_id,
                card,
                card_file,
                card_template,
                template_data,
                template_data_file,
                footer,
                *preserve_periods,
                &key(idempotency_key),
            )?;
            c.post(&format!("channels/{id}/deliver"), body).await
        }
        Im::Status {
            target,
            ingress,
            stage,
            detail,
        } => {
            let id = resolve_target(c, target).await?;
            c.post(
                &format!("channels/{id}/im/status"),
                json!({"ingress_id": ingress, "stage": stage, "detail": detail}),
            )
            .await
        }
        Im::Progress {
            channel,
            ingress,
            label,
            eta,
        } => status::execute_progress(c, channel, ingress, label, eta).await,
        Im::Upload {
            target,
            kind,
            file,
            content_type,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let data = B64.encode(fs::read(file)?);
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"upload_media","kind":kind,"file_name":file,"content_type":content_type.clone().unwrap_or_else(||"application/octet-stream".into()),"data_base64":data}})).await
        }
        Im::Intent {
            target,
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            c.get(&format!("channels/{id}/intents/{idempotency_key}"))
                .await
        }
        Im::Reconcile {
            target,
            intent_id,
            action,
            external_id,
            code,
            reason,
        } => {
            let id = resolve_target(c, target).await?;
            let resolution = reconcile_body(action, external_id, code, reason)?;
            c.post(
                &format!("channels/{id}/intents/{intent_id}/reconcile"),
                json!({"resolution":resolution}),
            )
            .await
        }
    }
}
