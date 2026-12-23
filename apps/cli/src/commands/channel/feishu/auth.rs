use super::*;
use serde_json::Map;
use std::fs;

#[derive(Subcommand)]
pub enum Auth {
    Status {
        #[command(flatten)]
        target: Target,
    },
    Login {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        expected_open_id: Option<String>,
        #[arg(long = "scope", value_name = "SCOPE")]
        scopes: Vec<String>,
        #[arg(long)]
        force: bool,
    },
    Poll {
        #[command(flatten)]
        target: Target,
        #[arg(long, alias = "device-code-handle")]
        session_id: Option<String>,
        #[arg(long)]
        force: bool,
    },
    Refresh {
        #[command(flatten)]
        target: Target,
    },
    Recover {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        payload_file: Option<String>,
        #[arg(long)]
        verified_open_id: Option<String>,
    },
    Revoke {
        #[command(flatten)]
        target: Target,
    },
}

fn read_payload(path: Option<&str>) -> Result<Option<String>> {
    match path {
        Some("-") => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text)?;
            Ok(Some(text))
        }
        Some(file) => Ok(Some(fs::read_to_string(file)?)),
        None => Ok(None),
    }
}

pub async fn execute(c: &Client, cmd: &Auth) -> Result {
    match cmd {
        Auth::Status { target } => {
            let id = resolve_optional(c, target).await?;
            c.get(&format!("channels/{id}/feishu/auth/status")).await
        }
        Auth::Login {
            target,
            expected_open_id,
            scopes,
            force,
        } => {
            let id = resolve_optional(c, target).await?;
            let mut body = Map::new();
            if let Some(open_id) = expected_open_id {
                body.insert("expected_open_id".into(), json!(open_id));
            }
            if !scopes.is_empty() {
                body.insert("scopes".into(), json!(scopes));
            }
            if *force {
                body.insert("force".into(), json!(true));
            }
            c.post(
                &format!("channels/{id}/feishu/auth/login"),
                Value::Object(body),
            )
            .await
        }
        Auth::Poll {
            target,
            session_id,
            force,
        } => {
            let id = resolve_optional(c, target).await?;
            let mut body = Map::new();
            if let Some(sid) = session_id {
                body.insert("session_id".into(), json!(sid));
            }
            if *force {
                body.insert("force".into(), json!(true));
            }
            c.post(
                &format!("channels/{id}/feishu/auth/poll"),
                Value::Object(body),
            )
            .await
        }
        Auth::Refresh { target } => {
            let id = resolve_optional(c, target).await?;
            c.post(&format!("channels/{id}/feishu/auth/refresh"), json!({}))
                .await
        }
        Auth::Recover {
            target,
            payload_file,
            verified_open_id,
        } => {
            let id = resolve_optional(c, target).await?;
            let mut body = Map::new();
            if let Some(payload) = read_payload(payload_file.as_deref())? {
                body.insert("payload".into(), json!(payload));
            }
            if let Some(open_id) = verified_open_id {
                body.insert("verified_open_id".into(), json!(open_id));
            }
            c.post(
                &format!("channels/{id}/feishu/auth/recover"),
                Value::Object(body),
            )
            .await
        }
        Auth::Revoke { target } => {
            let id = resolve_optional(c, target).await?;
            c.post(&format!("channels/{id}/feishu/auth/revoke"), json!({}))
                .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, Cli};
    use clap::Parser;

    #[test]
    fn parses_all_feishu_auth_subcommands() {
        let parsed = Cli::try_parse_from([
            "workshop",
            "channel",
            "feishu",
            "auth",
            "status",
            "--channel",
            "main",
        ])
        .unwrap();
        assert!(matches!(
            parsed.cmd,
            Action::Channel(Channel::Feishu(Feishu::Auth(Auth::Status { .. })))
        ));

        let login = Cli::try_parse_from([
            "workshop",
            "channel",
            "feishu",
            "auth",
            "login",
            "--channel",
            "main",
            "--expected-open-id",
            "ou_sample",
            "--scope",
            "im:message",
            "--force",
        ])
        .unwrap();
        match login.cmd {
            Action::Channel(Channel::Feishu(Feishu::Auth(Auth::Login {
                target,
                expected_open_id,
                scopes,
                force,
            }))) => {
                assert_eq!(target.channel.as_deref(), Some("main"));
                assert_eq!(expected_open_id.as_deref(), Some("ou_sample"));
                assert_eq!(scopes, vec!["im:message"]);
                assert!(force);
            }
            _ => panic!("expected feishu auth login"),
        }

        let poll = Cli::try_parse_from([
            "workshop",
            "channel",
            "feishu",
            "auth",
            "poll",
            "--device-code-handle",
            "sess_123",
        ])
        .unwrap();
        match poll.cmd {
            Action::Channel(Channel::Feishu(Feishu::Auth(Auth::Poll { session_id, .. }))) => {
                assert_eq!(session_id.as_deref(), Some("sess_123"));
            }
            _ => panic!("expected feishu auth poll"),
        }

        let refresh =
            Cli::try_parse_from(["workshop", "channel", "feishu", "auth", "refresh"]).unwrap();
        assert!(matches!(
            refresh.cmd,
            Action::Channel(Channel::Feishu(Feishu::Auth(Auth::Refresh { .. })))
        ));

        let recover = Cli::try_parse_from([
            "workshop",
            "channel",
            "feishu",
            "auth",
            "recover",
            "--payload-file",
            "grant.json",
            "--verified-open-id",
            "ou_sample",
        ])
        .unwrap();
        match recover.cmd {
            Action::Channel(Channel::Feishu(Feishu::Auth(Auth::Recover {
                payload_file,
                verified_open_id,
                ..
            }))) => {
                assert_eq!(payload_file.as_deref(), Some("grant.json"));
                assert_eq!(verified_open_id.as_deref(), Some("ou_sample"));
            }
            _ => panic!("expected feishu auth recover"),
        }

        let revoke =
            Cli::try_parse_from(["workshop", "channel", "feishu", "auth", "revoke"]).unwrap();
        assert!(matches!(
            revoke.cmd,
            Action::Channel(Channel::Feishu(Feishu::Auth(Auth::Revoke { .. })))
        ));
    }
}
