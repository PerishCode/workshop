use super::*;
use crate::routes::template::{provider, secret};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    collections::BTreeMap,
    fs::{self, DirBuilder, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path as FsPath, PathBuf},
};

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

fn fail<E>(_: E) -> Failure {
    Failure(StatusCode::INTERNAL_SERVER_ERROR, "vault failure".into())
}

fn key_path(dir: &FsPath) -> PathBuf {
    dir.join("secrets").join("interact.key")
}

fn read_key(path: &FsPath) -> std::io::Result<Vec<u8>> {
    let raw = fs::read(path)?;
    if raw.len() != KEY_LEN {
        return Err(std::io::Error::new(
            ErrorKind::InvalidData,
            "bad key length",
        ));
    }
    Ok(raw)
}

fn create_key(path: &FsPath) -> Api<()> {
    let parent = path.parent().ok_or_else(|| fail(()))?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(parent)
        .map_err(fail)?;
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(fail)?;
    let mut bytes = [0u8; KEY_LEN];
    SystemRandom::new().fill(&mut bytes).map_err(fail)?;
    let tmp = parent.join(format!("interact.key.tmp.{}", InteractionId::new()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(fail)?;
    file.write_all(&bytes).map_err(fail)?;
    file.sync_all().map_err(fail)?;
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match linked {
        Err(err) if err.kind() != ErrorKind::AlreadyExists => Err(fail(err)),
        _ => Ok(()),
    }
}

fn load_key(dir: &FsPath) -> Api<aead::LessSafeKey> {
    let path = key_path(dir);
    let raw = match read_key(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            create_key(&path)?;
            read_key(&path).map_err(fail)?
        }
        Err(err) => return Err(fail(err)),
    };
    let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, &raw).map_err(fail)?;
    Ok(aead::LessSafeKey::new(unbound))
}

fn aad(id: InteractionId) -> aead::Aad<Vec<u8>> {
    aead::Aad::from(id.to_string().into_bytes())
}

pub(crate) fn seal(
    dir: &FsPath,
    id: InteractionId,
    values: &BTreeMap<String, Value>,
) -> Api<(String, String)> {
    let key = load_key(dir)?;
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).map_err(fail)?;
    let mut buf = serde_json::to_vec(values).map_err(fail)?;
    let wrapped = aead::Nonce::assume_unique_for_key(nonce);
    key.seal_in_place_append_tag(wrapped, aad(id), &mut buf)
        .map_err(fail)?;
    Ok((B64.encode(buf), B64.encode(nonce)))
}

pub(crate) fn open(
    dir: &FsPath,
    id: InteractionId,
    ciphertext: &str,
    nonce: &str,
) -> Api<BTreeMap<String, Value>> {
    let key = load_key(dir)?;
    let mut buf = B64.decode(ciphertext).map_err(fail)?;
    let raw: [u8; NONCE_LEN] = B64
        .decode(nonce)
        .map_err(fail)?
        .try_into()
        .map_err(|_| fail(()))?;
    let wrapped = aead::Nonce::assume_unique_for_key(raw);
    let plain = key
        .open_in_place(wrapped, aad(id), &mut buf)
        .map_err(fail)?;
    serde_json::from_slice(plain).map_err(fail)
}

pub(crate) fn secret_ttl() -> time::Duration {
    let secs = std::env::var("WORKSHOP_INTERACT_SECRET_TTL_SECS")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(3600);
    time::Duration::seconds(secs)
}

pub(crate) fn settle(
    app: &App,
    db: &Store,
    group_id: GroupId,
    task_id: TaskId,
    verdict: Option<String>,
) -> Api<()> {
    let task = db.get_task(task_id)?.filter(|t| t.group_id == group_id);
    let Some(mut task) = task else {
        return Ok(());
    };
    if !matches!(
        task.status,
        TaskStatus::Open | TaskStatus::Submitted | TaskStatus::Verified
    ) {
        return Ok(());
    }
    let now = Clock::now_utc();
    task.status = TaskStatus::Settled;
    task.phase = TaskPhase::Done;
    task.progress = Some(100);
    task.started_at.get_or_insert(now);
    task.settled_at.get_or_insert(now);
    task.updated_at = now;
    if verdict.is_some() {
        task.verdict = verdict;
    }
    db.overwrite_task(&task)?;
    app.emit(db, Some(group_id), EventPayload::TaskChanged(task))
}

fn text(payload: &Value, key: &str) -> Option<String> {
    let raw = payload.get(key)?.as_str()?.trim();
    (!raw.is_empty()).then(|| raw.to_string())
}

fn invalid(message: &str) -> Failure {
    Failure(StatusCode::BAD_REQUEST, message.into())
}

struct Spec {
    name: Option<String>,
    tier: Option<Tier>,
    model: Option<String>,
    effort: Option<Effort>,
}

fn onboard(
    app: &App,
    db: &Store,
    payload: &Value,
    secrets: &BTreeMap<String, Value>,
    spec: Spec,
    wanted: bool,
) -> Api<()> {
    let name = text(payload, "name").ok_or_else(|| invalid("name required"))?;
    let harness = match text(payload, "harness").as_deref() {
        None | Some("codex") => HarnessKind::Codex,
        Some("pi") => HarnessKind::Pi,
        Some(_) => return Err(invalid("unsupported provider harness")),
    };
    let wire_api = match text(payload, "wire_api").as_deref() {
        None | Some("responses") => WireApi::Responses,
        Some("chat") => WireApi::Chat,
        Some("anthropic") => WireApi::Anthropic,
        Some(_) => return Err(invalid("unsupported wire_api")),
    };
    provider::validate_harness(harness, wire_api)?;
    let base_url = provider::validate_base_url(&text(payload, "base_url").unwrap_or_default())?;
    let key = secrets
        .get("$.api_key")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("api_key required"))?;
    if db.find_provider(&name)?.is_some() {
        return Err(Failure(StatusCode::CONFLICT, "provider name exists".into()));
    }
    let id = ProviderId::new();
    let hint = secret::set(&app.config.dir, id, key)?;
    let now = Clock::now_utc();
    let item = Provider {
        id,
        name: name.clone(),
        harness,
        base_url,
        wire_api,
        has_api_key: true,
        api_key_hint: hint,
        created_at: now,
        updated_at: now,
    };
    if let Err(err) = db.create_provider(&item) {
        let _ = secret::remove(&app.config.dir, id);
        return Err(err.into());
    }
    app.emit(db, None, EventPayload::ProviderChanged(item))?;
    if !wanted {
        return Ok(());
    }
    let model = spec.model.or_else(|| text(payload, "model"));
    let template = Template {
        id: TemplateId::new(),
        name: spec.name.unwrap_or(name),
        harness,
        tier: spec.tier.unwrap_or(Tier::Standard),
        model: model.ok_or_else(|| invalid("model required"))?,
        effort: spec.effort.unwrap_or(Effort::Medium),
        description: String::new(),
        context: String::new(),
        builtin: false,
        provider_id: Some(id),
        created_at: now,
        updated_at: now,
    };
    db.create_template(&template)?;
    app.emit(db, None, EventPayload::TemplateChanged(template))
}

async fn push_channel(app: App, runtime: workshop_channel::ChannelRuntimeSpec) {
    let id = runtime.channel_id;
    let err = match crate::bridge::channel::connect(&app, u64::MAX).await {
        Ok(Some(host)) => match host.upsert(runtime).await {
            Ok(()) => return,
            Err(err) => format!("channel host upsert failed: {err}"),
        },
        Ok(None) if env_disabled() => "channel host disabled".into(),
        Ok(None) => return,
        Err(err) => format!("channel host connect failed: {err}"),
    };
    crate::bridge::channel::pump::record_error(&app, id, ChannelStatus::Degraded, err).await;
}

fn env_disabled() -> bool {
    std::env::var("WORKSHOP_CHANNEL_HOST").is_ok_and(|v| v.eq_ignore_ascii_case("disabled"))
}

pub(crate) fn run_action(
    app: &App,
    db: &Store,
    mode: &Mode,
    item: &Interaction,
    payload: &Value,
    secrets: &BTreeMap<String, Value>,
) -> Api<bool> {
    match item.action.clone() {
        Some(InteractionAction::SettleTask { task_id, verdict }) => {
            settle(app, db, item.source_group_id, task_id, verdict)?;
            Ok(false)
        }
        Some(InteractionAction::OnboardChannel {
            channel_id,
            name,
            mode: action_mode,
            delivery_policy,
        }) if matches!(mode, Mode::Operator) => {
            let app_id = text(payload, "app_id").ok_or_else(|| invalid("app_id required"))?;
            let app_secret = secrets
                .get("$.app_secret")
                .or_else(|| secrets.get("app_secret"))
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("app_secret required"))?;
            let encrypt_key = secrets
                .get("$.encrypt_key")
                .or_else(|| secrets.get("encrypt_key"))
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| text(payload, "encrypt_key"));
            let verification_token = secrets
                .get("$.verification_token")
                .or_else(|| secrets.get("verification_token"))
                .and_then(Value::as_str)
                .map(String::from)
                .or_else(|| text(payload, "verification_token"));
            let id = channel_id.unwrap_or_else(ChannelId::new);
            let now = Clock::now_utc();
            let mut channel = db.get_channel(id)?.unwrap_or(Channel {
                id,
                name: name.unwrap_or_else(|| "Feishu".into()),
                kind: ChannelKind::Feishu,
                mode: action_mode.unwrap_or(ChannelMode::IngressOnly),
                status: ChannelStatus::Disconnected,
                delivery_policy: delivery_policy.unwrap_or(DeliveryPolicy::Disabled),
                preserve_periods: false,
                footer_mode: Default::default(),
                app_id: None,
                bot_open_id: None,
                admin_open_id: None,
                has_credentials: false,
                credential_hint: None,
                last_event_at: None,
                last_error: None,
                created_at: now,
                updated_at: now,
                retired_at: None,
                alert_agent_id: None,
            });
            channel.app_id = Some(app_id.clone());
            channel.bot_open_id = text(payload, "bot_open_id").or(channel.bot_open_id);
            channel.admin_open_id = text(payload, "admin_open_id").or(channel.admin_open_id);
            channel.has_credentials = true;
            let prefix = &app_secret[..app_secret.len().min(4)];
            let suffix = if app_secret.len() > 4 {
                &app_secret[app_secret.len() - 4..]
            } else {
                app_secret
            };
            channel.credential_hint = Some(if app_secret.len() <= 4 {
                format!("…{app_secret}")
            } else {
                format!("{prefix}…{suffix}")
            });
            channel.updated_at = now;
            let values = serde_json::json!({
                "app_id": app_id,
                "app_secret": app_secret,
                "encrypt_key": encrypt_key,
                "verification_token": verification_token,
            });
            let (ciphertext, nonce) =
                crate::bridge::channel::vault::seal(&app.config.dir, id, &values)?;
            let bot_secret = workshop_channel::BotSecret {
                app_id: app_id.clone(),
                app_secret: app_secret.to_string(),
                encrypt_key,
                verification_token,
            };
            let credential = crate::bridge::channel::vault::put_bot_and_issue_ingress(
                &app.config.dir,
                id,
                &bot_secret,
            )?;
            drop(bot_secret);
            let updated_at = now
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap_or_default();
            db.put_channel_secret(id, ciphertext.clone(), nonce.clone(), updated_at)?;
            db.save_channel(&channel)?;
            let app_for_host = app.clone();
            let runtime = workshop_channel::ChannelRuntimeSpec {
                channel_id: id,
                name: channel.name.clone(),
                kind: channel.kind,
                api_base: std::env::var("WORKSHOP_FEISHU_API_BASE").ok(),
                app_id: app_id.clone(),
                bot_open_id: channel.bot_open_id.clone(),
                credential,
                enabled: channel.mode != ChannelMode::Paused && !channel.is_retired(),
            };
            tokio::spawn(push_channel(app_for_host, runtime));
            app.emit(db, None, EventPayload::ChannelChanged(channel))?;
            Ok(true)
        }
        Some(InteractionAction::OnboardChannel { .. }) => Err(StatusCode::FORBIDDEN.into()),
        Some(InteractionAction::OnboardProvider {
            create_template,
            template_name,
            tier,
            model,
            effort,
        }) if matches!(mode, Mode::Operator) => {
            let wanted = create_template == Some(true) || template_name.is_some();
            let spec = Spec {
                name: template_name,
                tier,
                model,
                effort,
            };
            onboard(app, db, payload, secrets, spec, wanted)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}
