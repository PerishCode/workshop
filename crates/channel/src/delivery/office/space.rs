use super::plan::{Plan, Q, get, opt_json, opt_q, opt_seg, paged, post, proto, put, seg};
use crate::Result;
use serde_json::json;
use workshop_core::{OfficeAction as A, validate_office_range};

pub(crate) fn build_workspace(base: &str, action: &A) -> Result<Plan> {
    match action {
        A::ContactSearch {
            query,
            page_size,
            page_token,
        } => {
            let mut q = paged(*page_size, 50, page_token.as_deref());
            q.push(("query", query.clone()));
            get(format!("{base}/open-apis/contact/v3/users"), q)
        }
        A::ContactGet {
            user_id,
            user_id_type,
        } => {
            seg(user_id, "user_id")?;
            opt_seg(user_id_type, "user_id_type")?;
            let mut q: Q = Vec::new();
            opt_q(&mut q, "user_id_type", user_id_type);
            get(format!("{base}/open-apis/contact/v3/users/{user_id}"), q)
        }
        A::SheetsInfo { spreadsheet_token } => {
            seg(spreadsheet_token, "spreadsheet_token")?;
            let url = format!("{base}/open-apis/sheets/v3/spreadsheets/{spreadsheet_token}");
            get(url, vec![])
        }
        A::SheetsRead {
            spreadsheet_token,
            range,
        } => {
            seg(spreadsheet_token, "spreadsheet_token")?;
            validate_office_range(range, "range").map_err(proto)?;
            let url = format!(
                "{base}/open-apis/sheets/v2/spreadsheets/{spreadsheet_token}/values/{range}"
            );
            get(url, vec![])
        }
        A::SheetsWrite {
            spreadsheet_token,
            range,
            values,
        } => {
            seg(spreadsheet_token, "spreadsheet_token")?;
            validate_office_range(range, "range").map_err(proto)?;
            let url = format!("{base}/open-apis/sheets/v2/spreadsheets/{spreadsheet_token}/values");
            let body = json!({ "valueRange": { "range": range, "values": values } });
            put(url, body)
        }
        A::BitableTables {
            app_token,
            page_size,
            page_token,
        } => {
            seg(app_token, "app_token")?;
            let url = format!("{base}/open-apis/bitable/v1/apps/{app_token}/tables");
            get(url, paged(*page_size, 100, page_token.as_deref()))
        }
        A::BitableRecords {
            app_token,
            table_id,
            filter,
            page_size,
            page_token,
        } => {
            seg(app_token, "app_token")?;
            seg(table_id, "table_id")?;
            let mut q = paged(*page_size, 100, page_token.as_deref());
            opt_q(&mut q, "filter", filter);
            let url =
                format!("{base}/open-apis/bitable/v1/apps/{app_token}/tables/{table_id}/records");
            get(url, q)
        }
        A::BitableCreate {
            app_token,
            table_id,
            fields,
        } => {
            seg(app_token, "app_token")?;
            seg(table_id, "table_id")?;
            let url =
                format!("{base}/open-apis/bitable/v1/apps/{app_token}/tables/{table_id}/records");
            post(url, json!({ "fields": fields }))
        }
        A::BitableUpdate {
            app_token,
            table_id,
            record_id,
            fields,
        } => {
            seg(app_token, "app_token")?;
            seg(table_id, "table_id")?;
            seg(record_id, "record_id")?;
            let url = format!(
                "{base}/open-apis/bitable/v1/apps/{app_token}/tables/{table_id}/records/{record_id}"
            );
            put(url, json!({ "fields": fields }))
        }
        A::CalendarAgenda {
            calendar_id,
            start_time,
            end_time,
            page_size,
            page_token,
        } => {
            let cid = calendar_id.as_deref().unwrap_or("primary");
            seg(cid, "calendar_id")?;
            let mut q = paged(*page_size, 50, page_token.as_deref());
            q.push(("start_time", start_time.clone()));
            q.push(("end_time", end_time.clone()));
            let url = format!("{base}/open-apis/calendar/v4/calendars/{cid}/events");
            get(url, q)
        }
        A::CalendarFreebusy {
            time_min,
            time_max,
            user_id,
            room_id,
        } => {
            let mut body = json!({ "time_min": time_min, "time_max": time_max });
            opt_json(&mut body, "user_id", user_id);
            opt_json(&mut body, "room_id", room_id);
            post(format!("{base}/open-apis/calendar/v4/freebusy/list"), body)
        }
        A::TaskList {
            completed,
            page_size,
            page_token,
        } => {
            let mut q = paged(*page_size, 50, page_token.as_deref());
            if let Some(c) = completed {
                q.push(("completed", c.to_string()));
            }
            get(format!("{base}/open-apis/task/v2/tasks"), q)
        }
        A::TaskGet { task_guid } => {
            seg(task_guid, "task_guid")?;
            let url = format!("{base}/open-apis/task/v2/tasks/{task_guid}");
            get(url, vec![])
        }
        A::TaskCreate {
            summary,
            description,
            due_timestamp,
        } => {
            if summary.trim().is_empty() {
                return Err(proto("summary must not be empty"));
            }
            let mut body = json!({ "summary": summary });
            opt_json(&mut body, "description", description);
            if let Some(ts) = due_timestamp {
                body["due"] = json!({ "timestamp": ts });
            }
            post(format!("{base}/open-apis/task/v2/tasks"), body)
        }
        A::ApprovalGet { approval_code } => {
            seg(approval_code, "approval_code")?;
            let url = format!("{base}/open-apis/approval/v4/approvals/{approval_code}");
            get(url, vec![])
        }
        A::ApprovalList {
            page_size,
            page_token,
        } => get(
            format!("{base}/open-apis/approval/v4/approvals"),
            paged(*page_size, 50, page_token.as_deref()),
        ),
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::plan::{Plan, build_plan};
    use crate::{
        BotSecret, ChannelVault, MemoryKeyProvider, TenantTokenCache, build_http_client,
        delivery::{FeishuCredentials, OfficeClient},
    };
    use reqwest::Method as M;
    use serde_json::json;
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    use workshop_core::{ActorKind, CapabilityScope, ChannelId, OfficeAction as A};

    fn sugar_cases() -> Vec<(A, M, &'static str)> {
        let p = "/open-apis/drive/v1/permissions/doc_1/members";
        let perm_add = A::DriveAddPermission {
            token: "doc_1".into(),
            doc_type: "docx".into(),
            member_type: "openid".into(),
            member_id: "usr_1".into(),
            perm: "view".into(),
        };
        let perm_ls = A::DriveListPermissions {
            token: "doc_1".into(),
            doc_type: "docx".into(),
        };
        let c_search = A::ContactSearch {
            query: "alice".into(),
            page_size: Some(10),
            page_token: None,
        };
        let c_get = A::ContactGet {
            user_id: "usr_1".into(),
            user_id_type: None,
        };
        let s_info = A::SheetsInfo {
            spreadsheet_token: "sht_1".into(),
        };
        let s_read = A::SheetsRead {
            spreadsheet_token: "sht_1".into(),
            range: "Sheet1!A1:B2".into(),
        };
        let s_write = A::SheetsWrite {
            spreadsheet_token: "sht_1".into(),
            range: "Sheet1!A1:B1".into(),
            values: json!([["a", "b"]]),
        };
        let b_tables = A::BitableTables {
            app_token: "app_1".into(),
            page_size: None,
            page_token: None,
        };
        let b_rec = A::BitableRecords {
            app_token: "app_1".into(),
            table_id: "tbl_1".into(),
            filter: None,
            page_size: None,
            page_token: None,
        };
        let b_new = A::BitableCreate {
            app_token: "app_1".into(),
            table_id: "tbl_1".into(),
            fields: json!({"k": "v"}),
        };
        let b_upd = A::BitableUpdate {
            app_token: "app_1".into(),
            table_id: "tbl_1".into(),
            record_id: "rec_1".into(),
            fields: json!({"k": "w"}),
        };
        let cal_ag = A::CalendarAgenda {
            calendar_id: None,
            start_time: "1".into(),
            end_time: "2".into(),
            page_size: None,
            page_token: None,
        };
        let cal_fb = A::CalendarFreebusy {
            time_min: "2026-01-01T00:00:00Z".into(),
            time_max: "2026-01-02T00:00:00Z".into(),
            user_id: Some("usr_1".into()),
            room_id: None,
        };
        let t_ls = A::TaskList {
            completed: Some(false),
            page_size: None,
            page_token: None,
        };
        let t_get = A::TaskGet {
            task_guid: "tsk_1".into(),
        };
        let t_new = A::TaskCreate {
            summary: "Check".into(),
            description: None,
            due_timestamp: None,
        };
        let a_get = A::ApprovalGet {
            approval_code: "apr_1".into(),
        };
        let a_ls = A::ApprovalList {
            page_size: None,
            page_token: None,
        };
        let rec_url = "/open-apis/bitable/v1/apps/app_1/tables/tbl_1/records";
        vec![
            (perm_ls, M::GET, p),
            (perm_add, M::POST, p),
            (c_search, M::GET, "/open-apis/contact/v3/users"),
            (c_get, M::GET, "/open-apis/contact/v3/users/usr_1"),
            (s_info, M::GET, "/open-apis/sheets/v3/spreadsheets/sht_1"),
            (
                s_read,
                M::GET,
                "/open-apis/sheets/v2/spreadsheets/sht_1/values/Sheet1!A1:B2",
            ),
            (
                s_write,
                M::PUT,
                "/open-apis/sheets/v2/spreadsheets/sht_1/values",
            ),
            (b_tables, M::GET, "/open-apis/bitable/v1/apps/app_1/tables"),
            (b_rec, M::GET, rec_url),
            (b_new, M::POST, rec_url),
            (
                b_upd,
                M::PUT,
                "/open-apis/bitable/v1/apps/app_1/tables/tbl_1/records/rec_1",
            ),
            (
                cal_ag,
                M::GET,
                "/open-apis/calendar/v4/calendars/primary/events",
            ),
            (cal_fb, M::POST, "/open-apis/calendar/v4/freebusy/list"),
            (t_ls, M::GET, "/open-apis/task/v2/tasks"),
            (t_get, M::GET, "/open-apis/task/v2/tasks/tsk_1"),
            (t_new, M::POST, "/open-apis/task/v2/tasks"),
            (a_get, M::GET, "/open-apis/approval/v4/approvals/apr_1"),
            (a_ls, M::GET, "/open-apis/approval/v4/approvals"),
        ]
    }

    #[test]
    fn workspace_sugar_and_permissions_build_expected_plans() {
        let base = "https://mock.local";
        for (action, want_method, want_path) in sugar_cases() {
            let Plan::Json(method, url, _, _) = build_plan(base, &action).unwrap() else {
                panic!("expected json plan for {}", action.kind_name());
            };
            assert_eq!(method, want_method);
            assert_eq!(url, format!("{base}{want_path}"));
        }
    }

    async fn spawn_wiki_server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(accept_wiki_conns(listener));
        format!("http://{addr}")
    }

    async fn accept_wiki_conns(listener: TcpListener) {
        for _ in 0..2 {
            let Ok((mut sock, _)) = listener.accept().await else {
                continue;
            };
            serve_wiki_conn(&mut sock).await;
        }
    }

    async fn serve_wiki_conn(sock: &mut tokio::net::TcpStream) {
        let mut buf = [0u8; 4096];
        let n = sock.read(&mut buf).await.unwrap_or(0);
        let head = String::from_utf8_lossy(&buf[..n]).to_string();
        let body = if head.contains("tenant_access_token") {
            json!({"code":0,"tenant_access_token":"t-wiki-1","expire":7200})
        } else {
            json!({"code":0,"data":{"node":{"obj_type":"bitable","obj_token":"app_9"}}})
        }
        .to_string();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = sock.write_all(resp.as_bytes()).await;
    }

    #[tokio::test]
    async fn wiki_get_node_attaches_dereferenced_target() {
        let base = spawn_wiki_server().await;
        let dir = tempdir().unwrap();
        let keys = Arc::new(MemoryKeyProvider::random().unwrap());
        let vault = ChannelVault::with_provider(dir.path().join("vault"), keys);
        let cid = ChannelId::new();
        let bot = BotSecret {
            app_id: "cli_wiki".into(),
            app_secret: "sec_wiki".into(),
            encrypt_key: None,
            verification_token: None,
        };
        vault.put_bot(cid, "bot", &bot).unwrap();
        let handle = vault
            .issue_handle(cid, ActorKind::Bot, "bot", CapabilityScope::Delivery, 300)
            .unwrap();
        let client = OfficeClient::new(vault, TenantTokenCache::new(build_http_client().unwrap()));
        let creds = FeishuCredentials::with_api_base(handle, base);
        let action = A::WikiGetNode {
            token: "wik_9".into(),
            obj_type: None,
        };
        let out = client.execute(&creds, &action).await.unwrap();
        assert_eq!(out["dereferenced"]["obj_type"], "bitable");
        assert_eq!(out["dereferenced"]["obj_token"], "app_9");
    }
}
