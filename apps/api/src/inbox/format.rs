use super::*;

pub(super) fn into_handoff_items(entries: Vec<Entry>) -> Vec<Item> {
    entries.into_iter().map(into_handoff_item).collect()
}

fn into_handoff_item(mut entry: Entry) -> Item {
    if let Some(list) = materials_text(&entry.materials) {
        if !entry.item.body.is_empty() {
            entry.item.body.push('\n');
        }
        entry.item.body.push_str(&format!("[Materials: {list}]"));
    }
    entry.item
}

fn escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn materials_text(materials: &[(MaterialId, String)]) -> Option<String> {
    if materials.is_empty() {
        return None;
    }
    let list: Vec<String> = materials
        .iter()
        .map(|(id, name)| format!("{id} ({name})"))
        .collect();
    Some(list.join(", "))
}

fn task_body(task: &TaskNotice) -> String {
    let detail = task
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (task.action.as_str(), detail) {
        ("rejected", Some(v)) => format!("{}\n\nVerdict: {v}", task.title),
        (_, Some(s)) => format!("{}\n\n{s}", task.title),
        (_, None) => task.title.clone(),
    }
}

fn format_entry_xml(entry: &Entry) -> String {
    let mats = materials_text(&entry.materials)
        .map(|list| format!(" materials=\"{}\"", escape_attr(&list)))
        .unwrap_or_default();
    if let Some(t) = &entry.item.task {
        let body = task_body(t);
        return format!(
            "<workshop-task id=\"{}\" kind=\"{}\" action=\"{}\" from=\"{}\"{mats}>\n{}\n</workshop-task>",
            t.id,
            escape_attr(&t.kind),
            escape_attr(&t.action),
            escape_attr(&t.actor),
            body.trim_end_matches('\n'),
        );
    }
    format!(
        "<workshop-board seq=\"{}\" from=\"{}\"{mats}>\n{}\n</workshop-board>",
        entry.item.seq,
        escape_attr(&entry.item.author),
        entry.item.body.trim_end_matches('\n'),
    )
}

pub fn format_system_xml(event: &str, body: &str) -> String {
    format!(
        "<workshop-system event=\"{}\">\n{}\n</workshop-system>",
        escape_attr(event),
        body.trim_end_matches('\n'),
    )
}

fn append_materials(out: &mut String, materials: &[(MaterialId, String)]) {
    if let Some(list) = materials_text(materials) {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&format!("Materials: {list}"));
    }
}

fn format_entry_display(entry: &Entry) -> String {
    let mut out = if let Some(t) = &entry.item.task {
        task_body(t)
    } else {
        entry.item.body.clone()
    };
    append_materials(&mut out, &entry.materials);
    out
}

fn task_after(tail: &str) -> Option<TaskId> {
    let trimmed = tail.trim_start_matches(' ');
    let end = trimmed
        .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '-')
        .unwrap_or(trimmed.len());
    trimmed[..end].parse().ok()
}

fn marker_at(lower: &str, offset: usize) -> Option<usize> {
    let prev = lower[..offset].chars().next_back();
    if prev.is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
        return None;
    }
    let rest = &lower[offset..];
    ["task_id=\"", "task_id=", "task=\"", "task:", "task "]
        .iter()
        .find(|marker| rest.starts_with(**marker))
        .map(|marker| marker.len())
}

fn referenced_task(body: &str) -> Option<TaskId> {
    let lower = body.to_ascii_lowercase();
    let mut offset = 0;
    while offset < lower.len() {
        if let Some(len) = marker_at(&lower, offset) {
            if let Some(id) = task_after(&lower[offset + len..]) {
                return Some(id);
            }
            offset += len;
            continue;
        }
        offset += lower[offset..].chars().next()?.len_utf8();
    }
    None
}

pub(super) fn format_delivery(items: &[Entry]) -> routes::agent::Delivery {
    if let [only] = items {
        let wire = format_entry_xml(only);
        let display = format_entry_display(only);
        if let Some(t) = &only.item.task {
            return routes::agent::Delivery {
                wire,
                display,
                origin: TurnOrigin::Task,
                source_label: Some(format!("Task · {}", t.title)),
                source_ref: Some(format!("task:{}", t.id)),
                trigger_task_id: Some(t.id),
                steer: false,
            };
        }
        return routes::agent::Delivery {
            wire,
            display,
            origin: TurnOrigin::Board,
            source_label: Some(format!("Board #{} · {}", only.item.seq, only.item.author)),
            source_ref: Some(format!("board:{}", only.item.seq)),
            trigger_task_id: referenced_task(&only.item.body),
            steer: false,
        };
    }
    let inner: Vec<String> = items.iter().map(format_entry_xml).collect();
    let wire = format!(
        "<workshop-board-batch count=\"{}\">\n{}\n</workshop-board-batch>",
        items.len(),
        inner.join("\n"),
    );
    let sections: Vec<String> = items
        .iter()
        .map(|entry| {
            let head = match &entry.item.task {
                Some(t) => format!("**Task · {}**", t.title),
                None => format!("**Board #{} · {}**", entry.item.seq, entry.item.author),
            };
            let body = format_entry_display(entry);
            format!("{head}\n{body}")
        })
        .collect();
    routes::agent::Delivery {
        wire,
        display: sections.join("\n\n"),
        origin: TurnOrigin::Board,
        source_label: Some(format!("Board Inbox · {} messages", items.len())),
        source_ref: items.first().map(|e| format!("board:{}", e.item.seq)),
        trigger_task_id: items.iter().find_map(|e| {
            e.item
                .task
                .as_ref()
                .map(|t| t.id)
                .or_else(|| referenced_task(&e.item.body))
        }),
        steer: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_task(tid: TaskId) -> TaskNotice {
        TaskNotice {
            id: tid,
            kind: "implement".into(),
            action: "assigned".into(),
            actor: "Leader".into(),
            title: "W3-A".into(),
            detail: Some("Ship feature".into()),
        }
    }

    #[test]
    fn format_single_batch_task_and_system_xml() {
        let gid = GroupId::new();
        let mid = MaterialId::new();
        let one = Entry {
            item: Item {
                group_id: gid,
                seq: 7,
                author: "Lead \"A\"".into(),
                body: "Review spec".into(),
                queued_at: Instant::now(),
                task: None,
            },
            materials: vec![(mid, "spec".into())],
        };
        let single = format_delivery(std::slice::from_ref(&one));
        assert_eq!(single.origin, TurnOrigin::Board);
        assert_eq!(
            single.source_label.as_deref(),
            Some("Board #7 · Lead \"A\"")
        );
        assert_eq!(single.source_ref.as_deref(), Some("board:7"));
        let expected_board = format!(
            "<workshop-board seq=\"7\" from=\"Lead &quot;A&quot;\" materials=\"{mid} (spec)\">\nReview spec\n</workshop-board>"
        );
        assert_eq!(single.wire, expected_board);
        assert_eq!(
            single.display,
            format!("Review spec\n\nMaterials: {mid} (spec)")
        );
        let referenced = TaskId::new();
        let reference = Entry {
            item: Item {
                group_id: gid,
                seq: 10,
                author: "System".into(),
                body: format!("Review task {referenced}"),
                queued_at: Instant::now(),
                task: None,
            },
            materials: vec![],
        };
        assert_eq!(
            format_delivery(&[reference]).trigger_task_id,
            Some(referenced)
        );
        let noise_id = TaskId::new();
        assert_eq!(
            referenced_task(&format!("channel_id={noise_id} material {noise_id}")),
            None
        );
        assert_eq!(
            referenced_task(&format!("task:{referenced}")),
            Some(referenced)
        );
        assert_eq!(
            referenced_task(&format!("task_id=\"{referenced}\"")),
            Some(referenced)
        );
        assert_eq!(
            referenced_task(&format!("task=\"{referenced}\"")),
            Some(referenced)
        );
        assert_eq!(
            referenced_task(&format!("task_id={referenced}")),
            Some(referenced)
        );

        let two = Entry {
            item: Item {
                group_id: gid,
                seq: 8,
                author: "QA".into(),
                body: "Line one\n\nLine two".into(),
                queued_at: Instant::now(),
                task: None,
            },
            materials: vec![],
        };
        let batch = format_delivery(&[one, two]);
        assert_eq!(batch.origin, TurnOrigin::Board);
        assert_eq!(
            batch.source_label.as_deref(),
            Some("Board Inbox · 2 messages")
        );
        assert!(batch.wire.starts_with("<workshop-board-batch count=\"2\">"));
        assert!(batch.wire.ends_with("</workshop-board-batch>"));
        assert!(
            batch
                .wire
                .contains("<workshop-board seq=\"8\" from=\"QA\">")
        );
        assert!(batch.display.contains("**Board #7 · Lead \"A\"**"));
        assert!(batch.display.contains("**Board #8 · QA**"));

        let tid = TaskId::new();
        let task_entry = Entry {
            item: Item {
                group_id: gid,
                seq: 9,
                author: "System".into(),
                body: "@Dev Assigned".into(),
                queued_at: Instant::now(),
                task: Some(sample_task(tid)),
            },
            materials: vec![],
        };
        let task_deliv = format_delivery(&[task_entry]);
        assert_eq!(task_deliv.origin, TurnOrigin::Task);
        assert_eq!(task_deliv.source_label.as_deref(), Some("Task · W3-A"));
        assert_eq!(
            task_deliv.source_ref.as_deref(),
            Some(format!("task:{tid}").as_str())
        );
        let expected_task = format!(
            "<workshop-task id=\"{tid}\" kind=\"implement\" action=\"assigned\" from=\"Leader\">\nW3-A\n\nShip feature\n</workshop-task>"
        );
        assert_eq!(task_deliv.wire, expected_task);
        assert_eq!(task_deliv.display, "W3-A\n\nShip feature");

        assert_eq!(
            format_system_xml("resume_fallback", "Fresh thread"),
            "<workshop-system event=\"resume_fallback\">\nFresh thread\n</workshop-system>"
        );
    }
}
