use crate::types::{Config, ToolSpec};
use reqwest::{Certificate, Client, Method};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Clone)]
pub struct ControlClient {
    client: Option<Client>,
    base_url: String,
    token: String,
    group_id: String,
    agent_id: String,
}

impl ControlClient {
    pub fn from_config(config: &Config) -> Self {
        let base_url = config.api_url.trim_end_matches('/').to_string();
        let client = build_client(&config.ca_cert);
        Self {
            client,
            base_url,
            token: config.lease_token.clone(),
            group_id: config.group_id.to_string(),
            agent_id: config.agent_id.to_string(),
        }
    }

    pub async fn execute(&self, name: &str, args: &Value) -> (String, bool) {
        match name {
            "workshop_board_read" => self.board_read(args).await,
            "workshop_board_post" => self.board_post(args).await,
            "workshop_material_get" => self.material_get(args).await,
            "workshop_material_create" => self.material_create(args).await,
            "workshop_task_submit" => self.task_submit(args).await,
            "workshop_interact_create" => self.interact_create(args).await,
            other => (format!("unknown workshop tool: {other}"), true),
        }
    }

    async fn call(&self, method: Method, path: &str, body: Option<&Value>) -> (String, bool) {
        let Some(client) = &self.client else {
            return ("workshop control client unavailable".into(), true);
        };
        let url = format!("{}{path}", self.base_url);
        let mut req = client.request(method, &url).bearer_auth(&self.token);
        if let Some(payload) = body {
            req = req.json(payload);
        }
        let resp = match req.send().await {
            Ok(r) => r,
            Err(err) => return (format!("control request failed: {err}"), true),
        };
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        if status.is_success() {
            (text, false)
        } else {
            (format!("HTTP {}: {text}", status.as_u16()), true)
        }
    }

    async fn board_read(&self, args: &Value) -> (String, bool) {
        let mut query = Vec::new();
        if args["unread"].as_bool() == Some(true) {
            query.push("unread=true".to_string());
        }
        if args["ack"].as_bool() == Some(true) {
            query.push("ack=true".to_string());
        }
        if let Some(after) = args["after"].as_u64() {
            query.push(format!("after={after}"));
        }
        if let Some(limit) = args["limit"].as_u64() {
            query.push(format!("limit={limit}"));
        }
        let tail = if query.is_empty() {
            String::new()
        } else {
            format!("?{}", query.join("&"))
        };
        let path = format!("/api/v1/groups/{}/posts{tail}", self.group_id);
        self.call(Method::GET, &path, None).await
    }

    async fn board_post(&self, args: &Value) -> (String, bool) {
        let Some(body) = args["body"].as_str().filter(|s| !s.trim().is_empty()) else {
            return ("workshop_board_post requires 'body'".into(), true);
        };
        let mut payload = json!({
            "author_agent_id": self.agent_id,
            "body": body,
            "wake": args["wake"].as_bool().unwrap_or(false),
        });
        if let Some(mentions) = args.get("mentions") {
            payload["mentions"] = mentions.clone();
        }
        if let Some(ids) = args.get("material_ids") {
            payload["material_ids"] = ids.clone();
        }
        let path = format!("/api/v1/groups/{}/posts", self.group_id);
        self.call(Method::POST, &path, Some(&payload)).await
    }

    async fn material_get(&self, args: &Value) -> (String, bool) {
        let Some(id) = args["id"].as_str().filter(|s| !s.trim().is_empty()) else {
            return ("workshop_material_get requires 'id'".into(), true);
        };
        let path = format!("/api/v1/materials/{id}");
        self.call(Method::GET, &path, None).await
    }

    async fn material_create(&self, args: &Value) -> (String, bool) {
        let Some(name) = args["name"]
            .as_str()
            .or_else(|| args["title"].as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            return ("workshop_material_create requires 'name'".into(), true);
        };
        let Some(content) = args["content"].as_str().or_else(|| args["body"].as_str()) else {
            return ("workshop_material_create requires 'content'".into(), true);
        };
        let kind = args["kind"].as_str().unwrap_or("report");
        let payload = json!({
            "name": name,
            "kind": kind,
            "content": content,
            "author_agent_id": self.agent_id,
        });
        let path = format!("/api/v1/groups/{}/materials", self.group_id);
        self.call(Method::POST, &path, Some(&payload)).await
    }

    async fn task_submit(&self, args: &Value) -> (String, bool) {
        let Some(id) = args["task_id"].as_str().filter(|s| !s.trim().is_empty()) else {
            return ("workshop_task_submit requires 'task_id'".into(), true);
        };
        let mut payload = json!({
            "action": "submit",
            "wake": args["wake"].as_bool().unwrap_or(true),
        });
        if let Some(verdict) = args["verdict"]
            .as_str()
            .or_else(|| args["summary"].as_str())
        {
            payload["verdict"] = json!(verdict);
        }
        if let Some(ids) = args.get("material_ids") {
            payload["material_ids"] = ids.clone();
        } else if let Some(mid) = args["material_id"].as_str() {
            payload["material_ids"] = json!([mid]);
        }
        let path = format!("/api/v1/groups/{}/tasks/{id}/transition", self.group_id);
        self.call(Method::POST, &path, Some(&payload)).await
    }

    async fn interact_create(&self, args: &Value) -> (String, bool) {
        let Some(title) = args["title"]
            .as_str()
            .or_else(|| args["summary"].as_str())
            .filter(|s| !s.trim().is_empty())
        else {
            return ("workshop_interact_create requires 'title'".into(), true);
        };
        let schema = args
            .get("schema")
            .cloned()
            .unwrap_or_else(|| json!({ "type": "confirm" }));
        let mut payload = json!({
            "source_group_id": self.group_id,
            "title": title,
            "schema": schema,
            "route": args["route"].as_str().unwrap_or("hierarchical"),
        });
        if let Some(facts) = args.get("facts") {
            payload["facts"] = facts.clone();
        } else if let Some(detail) = args["detail"].as_str() {
            payload["facts"] = json!([detail]);
        }
        if let Some(priority) = args.get("priority") {
            payload["priority"] = priority.clone();
        }
        self.call(Method::POST, "/api/v1/interactions", Some(&payload))
            .await
    }
}

fn build_client(ca_cert: &Path) -> Option<Client> {
    let mut builder = Client::builder().timeout(Duration::from_secs(30));
    if ca_cert.is_file()
        && let Ok(pem) = fs::read(ca_cert)
        && let Ok(cert) = Certificate::from_pem(&pem)
    {
        builder = builder.add_root_certificate(cert);
    }
    builder.build().ok()
}

pub fn specs() -> Vec<ToolSpec> {
    vec![
        board_read_spec(),
        board_post_spec(),
        material_get_spec(),
        material_create_spec(),
        task_submit_spec(),
        interact_create_spec(),
    ]
}

fn board_read_spec() -> ToolSpec {
    ToolSpec {
        name: "workshop_board_read".into(),
        description: "Read messages from the group message board.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "unread": { "type": "boolean" },
                "ack": { "type": "boolean" },
                "after": { "type": "integer" },
                "limit": { "type": "integer" }
            }
        }),
    }
}

fn board_post_spec() -> ToolSpec {
    ToolSpec {
        name: "workshop_board_post".into(),
        description: "Post a message to the group message board.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "body": { "type": "string" },
                "mentions": { "type": "array", "items": { "type": "string" } },
                "material_ids": { "type": "array", "items": { "type": "string" } },
                "wake": { "type": "boolean" }
            },
            "required": ["body"]
        }),
    }
}

fn material_get_spec() -> ToolSpec {
    ToolSpec {
        name: "workshop_material_get".into(),
        description: "Fetch a published group material by id.".into(),
        parameters: json!({
            "type": "object",
            "properties": { "id": { "type": "string" } },
            "required": ["id"]
        }),
    }
}

fn material_create_spec() -> ToolSpec {
    ToolSpec {
        name: "workshop_material_create".into(),
        description: "Publish a new group material document.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "name": { "type": "string" },
                "kind": { "type": "string" },
                "content": { "type": "string" }
            },
            "required": ["name", "content"]
        }),
    }
}

fn task_submit_spec() -> ToolSpec {
    ToolSpec {
        name: "workshop_task_submit".into(),
        description: "Submit an assigned task with optional material ids.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "task_id": { "type": "string" },
                "verdict": { "type": "string" },
                "material_ids": { "type": "array", "items": { "type": "string" } },
                "wake": { "type": "boolean" }
            },
            "required": ["task_id"]
        }),
    }
}

fn interact_create_spec() -> ToolSpec {
    ToolSpec {
        name: "workshop_interact_create".into(),
        description: "Escalate a blocker or decision request via hierarchical route.".into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "title": { "type": "string" },
                "facts": { "type": "array", "items": { "type": "string" } },
                "schema": { "type": "object" },
                "route": { "type": "string" },
                "priority": { "type": "string" }
            },
            "required": ["title"]
        }),
    }
}

pub fn is_workshop_tool(name: &str) -> bool {
    matches!(
        name,
        "workshop_board_read"
            | "workshop_board_post"
            | "workshop_material_get"
            | "workshop_material_create"
            | "workshop_task_submit"
            | "workshop_interact_create"
    )
}
