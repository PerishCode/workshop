use super::cli::{last, run_ok, spawn_http};
use serde_json::{Value, json};

const GA: &str = "11111111-1111-4111-8111-111111111111";

#[test]
fn group_labels_and_secretary_inspect_wire_requests() {
    let dir = tempfile::tempdir().unwrap();
    let (origin, log) = spawn_http(dir.path());
    let s = dir.path();

    run_ok(
        s,
        &origin,
        &[],
        &[
            "group",
            "create",
            "--title",
            "Ops",
            "--label",
            "resident",
            "--label",
            "inspect:auto",
        ],
    );
    let (line, body) = last(&log);
    assert_eq!(line, "POST /api/v1/groups");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["labels"], json!(["resident", "inspect:auto"]));

    run_ok(
        s,
        &origin,
        &[],
        &[
            "group",
            "update",
            "--group",
            GA,
            "--label",
            "resident",
            "--label",
            "domain:ops",
            "--unlabel",
            "ephemeral",
        ],
    );
    let (line, body) = last(&log);
    assert_eq!(line, format!("PATCH /api/v1/groups/{GA}"));
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["add_labels"], json!(["resident", "domain:ops"]));
    assert_eq!(body["remove_labels"], json!(["ephemeral"]));

    run_ok(s, &origin, &[], &["group", "list", "--label", "resident"]);
    assert_eq!(
        last(&log).0,
        "GET /api/v1/groups?status=active&label=resident"
    );

    run_ok(s, &origin, &[], &["secretary", "inspect", "--group", GA]);
    let (line, body) = last(&log);
    assert_eq!(line, "POST /api/v1/secretary/inspect");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["group_id"], GA);
    assert_eq!(body["force"], false);

    run_ok(
        s,
        &origin,
        &[],
        &["secretary", "inspect", "--group", GA, "--force"],
    );
    let (line, body) = last(&log);
    assert_eq!(line, "POST /api/v1/secretary/inspect");
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(body["group_id"], GA);
    assert_eq!(body["force"], true);

    run_ok(
        s,
        &origin,
        &[],
        &["secretary", "inspections", "--limit", "5"],
    );
    assert_eq!(last(&log).0, "GET /api/v1/secretary/inspections?limit=5");
}
