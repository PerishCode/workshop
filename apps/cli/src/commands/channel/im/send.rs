use super::*;

fn template_source(data: &Option<String>, file: &Option<String>) -> Result<String> {
    data.clone()
        .or_else(|| file.as_ref().and_then(|path| fs::read_to_string(path).ok()))
        .ok_or_else(|| "--template-data or --template-data-file required".into())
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
    fn p93_footer_and_period_cli_flags() {
        for args in [
            vec![
                "workshop",
                "channel",
                "create",
                "--name",
                "x",
                "--footer-mode",
                "auto",
                "--preserve-periods",
                "true",
            ],
            vec![
                "workshop",
                "channel",
                "update",
                "x",
                "--footer-mode",
                "auto",
                "--preserve-periods",
                "true",
            ],
            vec![
                "workshop",
                "channel",
                "im",
                "send",
                "--channel",
                "x",
                "--text",
                "x",
                "--footer",
                "agent",
                "--raw-text",
                "--preserve-periods",
                "true",
            ],
            vec![
                "workshop",
                "channel",
                "im",
                "reply",
                "--channel",
                "x",
                "--message-id",
                "m",
                "--text",
                "x",
                "--footer",
                "agent",
                "--raw-text",
                "--preserve-periods",
                "true",
            ],
            vec![
                "workshop",
                "channel",
                "draft",
                "create",
                "x",
                "--markdown",
                "x",
                "--footer",
                "agent",
                "--raw-text",
                "--preserve-periods",
                "true",
            ],
        ] {
            crate::Cli::try_parse_from(args).unwrap();
        }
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
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"footer":footer,"raw_text":raw_text,"preserve_periods":preserve_periods,"action":{"action":"send_message","receive_id_type":receive_id_type,"receive_id":receive_id,"msg_type":mt,"content":ct}})).await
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
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"footer":footer,"raw_text":raw_text,"preserve_periods":preserve_periods,"action":{"action":"reply_message","message_id":message_id,"msg_type":mt,"content":ct,"reply_in_thread":reply_in_thread}})).await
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
            idempotency_key,
        } => {
            let id = resolve_target(c, target).await?;
            let raw = card
                .clone()
                .or_else(|| card_file.as_ref().and_then(|p| fs::read_to_string(p).ok()))
                .ok_or("--card or --card-file required")?;
            let value = if let Some(kind) = card_template {
                let source = template_source(template_data, template_data_file)?;
                workshop_channel::render_card_template(kind, &serde_json::from_str(&source)?)?
            } else {
                serde_json::from_str(&raw)?
            };
            c.post(&format!("channels/{id}/deliver"),json!({"idempotency_key":key(idempotency_key),"action":{"action":"patch_card","message_id":message_id,"card":value}})).await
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
