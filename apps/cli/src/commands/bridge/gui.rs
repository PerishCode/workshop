use crate::{Result, client::Client};
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::Subcommand;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use workshop_core::{GuiCommandOp, host_platform, normalize_platform};
#[derive(Subcommand)]
pub enum Command {
    Status,
    Windows,
    Tree {
        #[arg(long)]
        window: Option<String>,
        #[arg(long)]
        anchor: Option<String>,
        #[arg(long)]
        lint_only: bool,
    },
    Screenshot {
        #[arg(long)]
        window: Option<String>,
        #[arg(long)]
        anchor: Option<String>,
        #[arg(long)]
        route: Option<String>,
        #[arg(long)]
        theme: Option<String>,
        #[arg(long)]
        width: Option<u32>,
        #[arg(long)]
        height: Option<u32>,
        #[arg(long)]
        out: PathBuf,
    },
    Navigate {
        #[arg(long)]
        route: String,
    },
    Act {
        #[arg(long)]
        anchor: String,
        #[arg(long)]
        action: String,
        #[arg(long)]
        value: Option<String>,
    },
    Logs {
        #[arg(long)]
        limit: Option<usize>,
    },
    Perf,
    Relaunch,
}
fn request(platform: &str, session: &Option<String>, op: GuiCommandOp) -> Value {
    json!({"platform":platform,"session_id":session,"op":op})
}
fn save(reply: Value, path: &PathBuf) -> Result {
    let data = reply["data"].clone();
    let encoded = data
        .get("png_base64")
        .and_then(Value::as_str)
        .or_else(|| {
            data.get("data_url")
                .and_then(Value::as_str)
                .and_then(|v| v.strip_prefix("data:image/png;base64,"))
        })
        .ok_or("missing png_base64")?;
    let bytes = STANDARD.decode(encoded)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes)?;
    Ok(
        json!({"path":path,"width":data["width"],"height":data["height"],"scale_factor":data["scale_factor"],"lint_count":data["lint_count"]}),
    )
}
pub async fn execute(
    c: &Client,
    command: &Command,
    platform: Option<String>,
    session: Option<String>,
) -> Result {
    execute_with(
        c,
        command,
        platform.unwrap_or_else(|| host_platform().into()),
        session,
    )
    .await
}
async fn execute_with(
    c: &Client,
    command: &Command,
    platform: String,
    session: Option<String>,
) -> Result {
    let platform = normalize_platform(&platform);
    match command {
        Command::Status => c.get(&format!("gui/status?platform={platform}")).await,
        Command::Windows => {
            c.post(
                "gui/command",
                request(&platform, &session, GuiCommandOp::Windows),
            )
            .await
        }
        Command::Tree {
            window,
            anchor,
            lint_only,
        } => {
            let mut v = request(&platform, &session, GuiCommandOp::Tree);
            v["window_id"] = json!(window);
            v["anchor"] = json!(anchor);
            v["lint_only"] = json!(lint_only);
            c.post("gui/command", v).await
        }
        Command::Screenshot {
            window,
            anchor,
            route,
            theme,
            width,
            height,
            out,
        } => {
            let mut v = request(&platform, &session, GuiCommandOp::Screenshot);
            v["window_id"] = json!(window);
            v["anchor"] = json!(anchor);
            v["route"] = json!(route);
            v["theme"] = json!(theme);
            v["width"] = json!(width);
            v["height"] = json!(height);
            save(c.post("gui/command", v).await?, out)
        }
        Command::Navigate { route } => {
            let mut v = request(&platform, &session, GuiCommandOp::Navigate);
            v["route"] = json!(route);
            c.post("gui/command", v).await
        }
        Command::Act {
            anchor,
            action,
            value,
        } => {
            let mut v = request(&platform, &session, GuiCommandOp::Act);
            v["anchor"] = json!(anchor);
            v["action"] = json!(action);
            v["value"] = json!(value);
            c.post("gui/command", v).await
        }
        Command::Logs { limit } => {
            let mut v = request(&platform, &session, GuiCommandOp::Logs);
            v["limit"] = json!(limit);
            c.post("gui/command", v).await
        }
        Command::Perf => {
            c.post(
                "gui/command",
                request(&platform, &session, GuiCommandOp::Perf),
            )
            .await
        }
        Command::Relaunch => {
            c.post(
                "gui/command",
                request(&platform, &session, GuiCommandOp::Relaunch),
            )
            .await
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_platform() {
        assert_eq!(normalize_platform(host_platform()), host_platform());
    }
    #[test]
    fn saves_png_data_to_bare_and_nested_paths() {
        let dir = tempfile::tempdir().unwrap();
        let png = STANDARD.encode([137_u8, 80, 78, 71]);
        for (path, value) in [
            (PathBuf::from("smoke.png"), json!({"png_base64": png})),
            (
                dir.path().join("nested/smoke.png"),
                json!({"data_url": format!("data:image/png;base64,{png}")}),
            ),
        ] {
            let target = if path.is_absolute() {
                path
            } else {
                dir.path().join(path)
            };
            let mut data = value;
            data["width"] = json!(2);
            data["height"] = json!(3);
            data["scale_factor"] = json!(1.0);
            data["lint_count"] = json!(0);
            let output = save(json!({"data": data}), &target).unwrap();
            assert_eq!(fs::read(&target).unwrap(), [137, 80, 78, 71]);
            assert_eq!(output["width"], 2);
            assert_eq!(output["height"], 3);
            assert_eq!(output["scale_factor"], 1.0);
            assert_eq!(output["lint_count"], 0);
        }
    }
    #[test]
    fn parses_all_commands() {
        for command in [
            Command::Status,
            Command::Windows,
            Command::Perf,
            Command::Relaunch,
        ] {
            let _ = command;
        }
    }
}
