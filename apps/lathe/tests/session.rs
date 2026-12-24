use lathe::session::compact;
use lathe::session::store::{Compaction, Entry, SessionStore};
use lathe::{Message, ToolCall, ToolResult};
use serde_json::json;

#[test]
fn session_resume_and_fork_preserve_parent() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions");
    let (parent, _) = SessionStore::open(&sessions, "m", None, None).unwrap();
    parent.append_message(&Message::user("hello")).unwrap();
    parent
        .append_message(&Message::assistant("world".into(), None, Vec::new()))
        .unwrap();
    let parent_ref = parent.thread_ref();
    let parent_before = std::fs::read_to_string(parent.path()).unwrap();

    let (resumed, entries) = SessionStore::open(&sessions, "m", Some(&parent_ref), None).unwrap();
    assert_eq!(resumed.thread_ref(), parent_ref);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].message.text, "hello");

    let (forked, fentries) = SessionStore::open(&sessions, "m", None, Some(&parent_ref)).unwrap();
    assert_ne!(forked.thread_ref(), parent_ref);
    assert_eq!(fentries.len(), 2);
    forked.append_message(&Message::user("child only")).unwrap();
    let parent_after = std::fs::read_to_string(parent.path()).unwrap();
    assert_eq!(parent_before, parent_after);
    let (_, check_fork) =
        SessionStore::open(&sessions, "m", Some(&forked.thread_ref()), None).unwrap();
    assert_eq!(check_fork.len(), 3);
}

#[test]
fn resume_and_fork_reconstruct_from_latest_compaction_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let sessions = dir.path().join("sessions");
    let (store, _) = SessionStore::open(&sessions, "m", None, None).unwrap();
    store.append_message(&Message::user("old turn 1")).unwrap();
    store.append_message(&Message::user("old turn 2")).unwrap();
    let kept = store.append_message(&Message::user("kept tail")).unwrap();
    let cp = Compaction {
        id: "cp-1".into(),
        ts: "2026-01-01T00:00:00Z".into(),
        summary: "<CONTEXT_SUMMARY>\nsummary one\n</CONTEXT_SUMMARY>".into(),
        kept_from_entry_id: Some(kept.id.clone()),
        pre_tokens: 1000,
        post_tokens: 120,
    };
    store.append_compaction(&cp).unwrap();
    store.append_message(&Message::user("after cp 1")).unwrap();

    let (_, resumed) = SessionStore::open(&sessions, "m", Some(&store.thread_ref()), None).unwrap();
    let texts: Vec<&str> = resumed.iter().map(|e| e.message.text.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            "<CONTEXT_SUMMARY>\nsummary one\n</CONTEXT_SUMMARY>",
            "kept tail",
            "after cp 1",
        ]
    );

    let raw = std::fs::read_to_string(store.path()).unwrap();
    assert!(raw.contains("\"type\":\"compaction\""));
    assert!(raw.contains("\"pre_tokens\":1000"));
    assert!(raw.contains("\"post_tokens\":120"));
    assert!(raw.contains("old turn 1"));

    let (forked, fentries) =
        SessionStore::open(&sessions, "m", None, Some(&store.thread_ref())).unwrap();
    let ftexts: Vec<&str> = fentries.iter().map(|e| e.message.text.as_str()).collect();
    assert_eq!(ftexts, texts);
    assert_ne!(forked.thread_ref(), store.thread_ref());
}

#[test]
fn split_index_preserves_tool_use_and_result_pairing() {
    let entries = vec![
        Entry::new(Message::user("start")),
        Entry::new(Message::assistant(
            String::new(),
            None,
            vec![ToolCall {
                id: "c1".into(),
                name: "read_files".into(),
                arguments: json!({ "path": "a.rs" }),
                extra_content: None,
            }],
        )),
        Entry::new(Message::tool(ToolResult {
            call_id: "c1".into(),
            name: "read_files".into(),
            content: "ok".into(),
            is_error: false,
        })),
        Entry::new(Message::assistant("done".into(), None, Vec::new())),
    ];
    let split = compact::split_index(&entries, 2);
    assert_eq!(split, 1);
    assert_eq!(entries[split].message.tool_calls[0].id, "c1");
}

#[test]
fn tool_call_extra_content_round_trips() {
    let message = Message::assistant(
        String::new(),
        Some("thinking".into()),
        vec![ToolCall {
            id: "c1".into(),
            name: "bash".into(),
            arguments: json!({"command":"pwd"}),
            extra_content: Some(json!({"google": {"thought_signature": "sig"}})),
        }],
    );
    let encoded = serde_json::to_string(&message).unwrap();
    let decoded: Message = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, message);
}

#[test]
fn parse_compact_command_matches_only_command_prefix() {
    assert_eq!(compact::parse_compact_command("/compact"), Some("".into()));
    assert_eq!(
        compact::parse_compact_command("/compact Preserve XYZ"),
        Some("Preserve XYZ".into())
    );
    assert_eq!(compact::parse_compact_command("/compaction"), None);
    assert_eq!(compact::parse_compact_command("please /compact"), None);
}
