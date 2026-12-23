use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime as Clock;

pub fn normalize_platform(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "darwin" | "mac" | "osx" | "macos" => "macos".into(),
        "win" | "win32" | "windows" => "windows".into(),
        "linux" => "linux".into(),
        value => value.into(),
    }
}

pub fn host_platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        "windows" => "windows",
        _ => "unknown",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GuiSourceLoc {
    pub file: String,
    pub line: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuiLayoutIssue {
    ZeroSize,
    Clipped,
    Overflow,
    Overlap,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuiWindowKind {
    Live,
    Inspection,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiWindow {
    pub id: String,
    pub title: String,
    pub kind: GuiWindowKind,
    pub route: Option<String>,
    pub bounds: GuiRect,
    pub scale_factor: f64,
    pub theme: Option<String>,
    pub focused: bool,
    pub visible: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiNode {
    pub anchor_id: Option<String>,
    pub role: String,
    pub label: Option<String>,
    pub value: Option<String>,
    pub bounds: GuiRect,
    pub visible: bool,
    pub enabled: bool,
    pub focused: bool,
    pub source: Option<GuiSourceLoc>,
    pub lint: Vec<GuiLayoutIssue>,
    pub children: Vec<GuiNode>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiHello {
    pub session_id: String,
    pub platform: String,
    pub pid: u32,
    pub app_version: String,
    pub build_sha: Option<String>,
    pub capabilities: Vec<String>,
    pub active_route: Option<String>,
    pub windows: Vec<GuiWindow>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiPeerInfo {
    pub session_id: String,
    pub platform: String,
    pub pid: u32,
    pub app_version: String,
    pub build_sha: Option<String>,
    pub capabilities: Vec<String>,
    pub active_route: Option<String>,
    pub windows: Vec<GuiWindow>,
    #[serde(with = "time::serde::rfc3339")]
    pub connected_at: Clock,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuiCommandOp {
    Status,
    Windows,
    Tree,
    Screenshot,
    Navigate,
    Act,
    Logs,
    Perf,
    Relaunch,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiCommandRequest {
    pub platform: Option<String>,
    pub session_id: Option<String>,
    pub op: GuiCommandOp,
    pub window_id: Option<String>,
    pub anchor: Option<String>,
    pub lint_only: Option<bool>,
    pub route: Option<String>,
    pub theme: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub action: Option<String>,
    pub value: Option<String>,
    pub limit: Option<usize>,
    pub timeout_ms: Option<u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiCommandResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default)]
    pub data: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuiStatus {
    pub connected: bool,
    pub platform: Option<String>,
    pub peers: Vec<GuiPeerInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_platforms() {
        assert_eq!(
            normalize_platform(&format!(" {} ", ["dar", "win"].concat())),
            "macos"
        );
        assert_eq!(normalize_platform("WIN32"), "windows");
        assert_eq!(normalize_platform(" Linux "), "linux");
        assert_eq!(normalize_platform(" Other "), "other");
    }
    #[test]
    fn round_trips_types() {
        let rect = GuiRect {
            x: 1.0,
            y: 2.0,
            width: 3.0,
            height: 4.0,
        };
        let window = GuiWindow {
            id: "main".into(),
            title: "Main".into(),
            kind: GuiWindowKind::Live,
            route: None,
            bounds: rect.clone(),
            scale_factor: 1.0,
            theme: None,
            focused: true,
            visible: true,
        };
        let hello = GuiHello {
            session_id: "s".into(),
            platform: "macos".into(),
            pid: 1,
            app_version: "1".into(),
            build_sha: None,
            capabilities: vec!["tree".into()],
            active_route: None,
            windows: vec![window],
        };
        assert_eq!(
            serde_json::from_value::<GuiHello>(serde_json::to_value(hello.clone()).unwrap())
                .unwrap(),
            hello
        );
        assert_eq!(
            serde_json::from_value::<GuiRect>(serde_json::to_value(rect.clone()).unwrap()).unwrap(),
            rect
        );
        for op in [
            GuiCommandOp::Status,
            GuiCommandOp::Windows,
            GuiCommandOp::Tree,
            GuiCommandOp::Screenshot,
            GuiCommandOp::Navigate,
            GuiCommandOp::Act,
            GuiCommandOp::Logs,
            GuiCommandOp::Perf,
            GuiCommandOp::Relaunch,
        ] {
            let encoded = serde_json::to_value(op.clone()).unwrap();
            let decoded = serde_json::from_value::<GuiCommandOp>(encoded).unwrap();
            assert_eq!(decoded, op);
        }
    }
}
