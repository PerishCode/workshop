use super::http::BrokerActorCtx;
use crate::{
    BotSecret, ChannelVault, MemoryKeyProvider, TenantTokenCache, UserSecret, build_http_client,
    delivery::{BrokerPolicy, CapabilityBroker, FeishuCredentials},
};
use std::sync::Arc;
use tempfile::tempdir;
use time::OffsetDateTime;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use workshop_core::{
    ActorKind, BrokerMethod, BrokerRequest, CapabilityScope, ChannelId, CredentialHandle,
    UserGrantStatus,
};

fn seed_vault(
    status: UserGrantStatus,
    expires_at: Option<OffsetDateTime>,
    scopes: Vec<String>,
) -> (
    tempfile::TempDir,
    CapabilityBroker,
    FeishuCredentials,
    CredentialHandle,
    CredentialHandle,
) {
    let dir = tempdir().unwrap();
    let keys = Arc::new(MemoryKeyProvider::random().unwrap());
    let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
    let cid = ChannelId::new();
    let bot = BotSecret {
        app_id: "cli_dual".into(),
        app_secret: "sec_dual_bot".into(),
        encrypt_key: None,
        verification_token: None,
    };
    vault.put_bot(cid, "bot", &bot).unwrap();
    let user = UserSecret {
        app_id: "cli_dual".into(),
        access_token: "usr_tok_secret_123".into(),
        refresh_token: None,
        scopes,
        expires_at,
        refresh_expires_at: None,
        expected_open_id: None,
        bound_open_id: None,
        token_stamp: None,
        retained_return: None,
        status,
        last_error: None,
    };
    vault.put_user(cid, "user", &user).unwrap();
    let bot_h = vault
        .issue_handle(cid, ActorKind::Bot, "bot", CapabilityScope::Delivery, 300)
        .unwrap();
    let ur = vault
        .issue_handle(cid, ActorKind::User, "user", CapabilityScope::UserRead, 300)
        .unwrap();
    let uw = vault
        .issue_handle(
            cid,
            ActorKind::User,
            "user",
            CapabilityScope::UserWrite,
            300,
        )
        .unwrap();
    let broker = CapabilityBroker::new(vault, TenantTokenCache::new(build_http_client().unwrap()));
    let creds = FeishuCredentials::with_api_base(bot_h, "http://127.0.0.1:9");
    (dir, broker, creds, ur, uw)
}

async fn spawn_echo_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        for _ in 0..4 {
            let Ok((mut sock, _)) = listener.accept().await else {
                continue;
            };
            let mut buf = [0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let auth = head
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                .unwrap_or("")
                .to_string();
            let body = serde_json::json!({"code": 0, "data": {"auth": auth}}).to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn dual_actor_user_read_and_write_succeed_and_audit() {
    let base = spawn_echo_server().await;
    let scopes = vec![
        "calendar:calendar:readonly".into(),
        "task:task:write".into(),
    ];
    let exp = Some(OffsetDateTime::now_utc() + time::Duration::hours(1));
    let (_dir, broker, mut creds, ur, uw) = seed_vault(UserGrantStatus::Active, exp, scopes);
    creds.api_base = Some(base);

    let rctx = BrokerActorCtx {
        actor: ActorKind::User,
        user_handle: Some(ur),
        delegated_by: Some("leader#agent".into()),
    };
    let (res, audit) = broker
        .execute_audited(
            &creds,
            &BrokerRequest {
                method: BrokerMethod::Get,
                path: "/open-apis/calendar/v4/calendars".into(),
                query: vec![],
                body: None,
                idempotency_key: None,
                reason: None,
            },
            &BrokerPolicy::read_only(),
            &rctx,
        )
        .await;
    let ok = res.unwrap();
    assert_eq!(ok.status, 200);
    let audit = audit.unwrap();
    assert!(audit.allowed);
    assert_eq!(audit.actor_kind, ActorKind::User);
    assert_eq!(audit.delegated_by.as_deref(), Some("leader#agent"));
    assert!(
        !serde_json::to_string(&audit)
            .unwrap()
            .contains("usr_tok_secret_123")
    );

    let wctx = BrokerActorCtx {
        actor: ActorKind::User,
        user_handle: Some(uw),
        delegated_by: Some("Operator".into()),
    };
    let (wres, waudit) = broker
        .execute_audited(
            &creds,
            &BrokerRequest {
                method: BrokerMethod::Post,
                path: "/open-apis/task/v2/tasks".into(),
                query: vec![],
                body: Some(serde_json::json!({"summary": "Dual actor"})),
                idempotency_key: Some("idem-dual-1".into()),
                reason: None,
            },
            &BrokerPolicy::with_writes(Some(vec!["task:task:write".into()])),
            &wctx,
        )
        .await;
    assert!(wres.is_ok());
    assert!(waudit.unwrap().is_write);
}

#[tokio::test]
async fn dual_actor_denies_inactive_expired_missing_scope_and_hard_block() {
    let past = Some(OffsetDateTime::now_utc() - time::Duration::minutes(5));
    let (_d1, b1, c1, ur1, _) = seed_vault(
        UserGrantStatus::Revoked,
        None,
        vec!["calendar:calendar:readonly".into()],
    );
    let ctx1 = BrokerActorCtx {
        actor: ActorKind::User,
        user_handle: Some(ur1),
        delegated_by: None,
    };
    let get_cal = BrokerRequest {
        method: BrokerMethod::Get,
        path: "/open-apis/calendar/v4/calendars".into(),
        query: vec![],
        body: None,
        idempotency_key: None,
        reason: None,
    };
    let (e1, a1) = b1
        .execute_audited(&c1, &get_cal, &BrokerPolicy::read_only(), &ctx1)
        .await;
    assert!(e1.is_err());
    assert_eq!(a1.unwrap().error_code.as_deref(), Some("auth_denied"));

    let (_d2, b2, c2, ur2, _) = seed_vault(
        UserGrantStatus::Active,
        past,
        vec!["calendar:calendar:readonly".into()],
    );
    let ctx2 = BrokerActorCtx {
        actor: ActorKind::User,
        user_handle: Some(ur2),
        delegated_by: None,
    };
    let (e2, a2) = b2
        .execute_audited(&c2, &get_cal, &BrokerPolicy::read_only(), &ctx2)
        .await;
    assert!(e2.is_err());
    assert_eq!(a2.unwrap().error_code.as_deref(), Some("auth_denied"));

    let (_d3, b3, c3, ur3, _) = seed_vault(UserGrantStatus::Active, None, vec![]);
    let ctx3 = BrokerActorCtx {
        actor: ActorKind::User,
        user_handle: Some(ur3),
        delegated_by: None,
    };
    let (e3, a3) = b3
        .execute_audited(&c3, &get_cal, &BrokerPolicy::read_only(), &ctx3)
        .await;
    assert!(e3.is_err());
    assert_eq!(a3.unwrap().error_code.as_deref(), Some("auth_denied"));

    let hard = BrokerRequest {
        method: BrokerMethod::Get,
        path: "/open-apis/authen/v1/user_info".into(),
        query: vec![],
        body: None,
        idempotency_key: None,
        reason: None,
    };
    let (e4, a4) = b3
        .execute_audited(&c3, &hard, &BrokerPolicy::with_writes(None), &ctx3)
        .await;
    assert!(e4.is_err());
    assert_eq!(a4.unwrap().error_code.as_deref(), Some("hard_blocked"));
}
