pub use super::profile::{Profile, preflight, profile};
use crate::{Result, client::Client};
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::{Args, Subcommand};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use std::{io::Write, process::Stdio};

const HIJACK_MESSAGE: &str = "Refused: agent processes cannot mutate the operator's shared browser (navigate/reload/act). Use an isolated Playwright instance or a managed profile via 'workshop browser profile' / '--profile <name>'. Pass --hijack-operator-browser only for explicit operator-approved debugging.";

#[derive(Subcommand)]
pub enum Browser {
    #[command(subcommand)]
    Profile(Profile),
    Setup {
        #[arg(long, alias = "print")]
        no_open: bool,
    },
    Status,
    Tabs {
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
    Dom {
        #[arg(long, alias = "tab-id")]
        tab: Option<i64>,
        #[arg(long)]
        selector: Option<String>,
        #[arg(long)]
        max_chars: Option<usize>,
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
    Console {
        #[arg(long, alias = "tab-id")]
        tab: Option<i64>,
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
    Network {
        #[arg(long, alias = "tab-id")]
        tab: Option<i64>,
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
    Screenshot {
        #[arg(long, alias = "tab-id")]
        tab: Option<i64>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
    Reload {
        #[arg(long, alias = "tab-id")]
        tab: Option<i64>,
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
    Navigate {
        #[arg(long)]
        url: String,
        #[arg(long, alias = "tab-id")]
        tab: Option<i64>,
        #[arg(long, alias = "timeout")]
        timeout_ms: Option<u64>,
    },
}

#[derive(Args)]
pub struct BrowserArgs {
    #[arg(long, global = true)]
    pub profile: Option<String>,
    #[arg(long, global = true)]
    pub hijack_operator_browser: bool,
    #[command(subcommand)]
    pub command: Browser,
}
fn payload(
    command: &str,
    tab: Option<i64>,
    url: Option<&str>,
    selector: Option<&str>,
    max_chars: Option<usize>,
    timeout_ms: Option<u64>,
    profile: Option<&str>,
    hijack_operator_browser: bool,
) -> Value {
    let mut body = serde_json::Map::new();
    body.insert("command".into(), json!(command));
    if let Some(id) = tab {
        body.insert("tab_id".into(), json!(id));
    }
    if let Some(target) = url {
        body.insert("url".into(), json!(target));
    }
    if let Some(sel) = selector {
        body.insert("selector".into(), json!(sel));
    }
    if let Some(limit) = max_chars {
        body.insert("max_chars".into(), json!(limit));
    }
    if let Some(ms) = timeout_ms {
        body.insert("timeout_ms".into(), json!(ms));
    }
    if let Some(name) = profile.filter(|name| !name.trim().is_empty()) {
        body.insert("profile".into(), json!(name));
    }
    if hijack_operator_browser {
        body.insert("hijack_operator_browser".into(), json!(true));
    }
    Value::Object(body)
}

fn save_screenshot(reply: Value, out: &Path) -> Result {
    let raw = reply["data"]["data_base64"]
        .as_str()
        .ok_or("missing screenshot data_base64")?;
    let encoded = raw
        .split_once(";base64,")
        .map(|(_, rest)| rest)
        .unwrap_or(raw);
    let bytes = STANDARD.decode(encoded.trim())?;
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(out, &bytes)?;
    let mime = reply["data"]["mime"].as_str().unwrap_or("image/png");
    Ok(json!({
        "ok": true,
        "path": out,
        "bytes": bytes.len(),
        "mime": mime,
    }))
}

fn copy_clipboard(text: &str) -> bool {
    if !cfg!(target_os = "macos") {
        return false;
    }
    let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(text.as_bytes()).is_err()
    {
        return false;
    }
    child.wait().is_ok_and(|s| s.success())
}

fn write_bootstrap(ext_dir: &Path, api_url: &str) -> Result<String> {
    let clean = api_url.trim().trim_end_matches('/').to_string();
    let target = ext_dir.join("bootstrap.json");
    let body = serde_json::to_string_pretty(&json!({ "apiUrl": clean }))? + "\n";
    fs::write(&target, body)?;
    Ok(clean)
}

pub fn setup(dir: &Path, api_url: &str, no_open: bool) -> Result {
    let ext_dir = dir.join("embeds").join("chrome");
    if !ext_dir.join("manifest.json").is_file() {
        return Err(format!(
            "chrome extension not installed at {}; run pnpm -C tools/install start",
            ext_dir.display()
        )
        .into());
    }
    let clean_url = write_bootstrap(&ext_dir, api_url)?;
    let path_str = ext_dir.to_string_lossy().to_string();
    let mut clipboard = false;
    let mut revealed = false;
    if !no_open && cfg!(target_os = "macos") {
        clipboard = copy_clipboard(&path_str);
        revealed = Command::new("/usr/bin/open")
            .args(["-R", &path_str])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        let _ = Command::new("/usr/bin/open")
            .args(["-a", "Google Chrome", "chrome://extensions"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    Ok(json!({
        "extension_dir": path_str,
        "api_url": clean_url,
        "clipboard": clipboard,
        "revealed": revealed,
        "hint": "Drag the highlighted chrome folder directly onto chrome://extensions (Developer mode), or click Load Unpacked and press Cmd+Shift+G, Cmd+V, Enter.",
    }))
}

pub async fn execute(c: &Client, b: &Browser) -> Result {
    execute_guarded(c, b, None, false, false).await
}

fn guard(
    b: &Browser,
    profile: Option<&str>,
    hijack_operator_browser: bool,
    agent: bool,
) -> Result<()> {
    if agent
        && profile.is_none()
        && !hijack_operator_browser
        && matches!(b, Browser::Navigate { .. } | Browser::Reload { .. })
    {
        return Err(HIJACK_MESSAGE.into());
    }
    Ok(())
}

pub async fn execute_guarded(
    c: &Client,
    b: &Browser,
    profile: Option<&str>,
    hijack_operator_browser: bool,
    agent: bool,
) -> Result {
    guard(b, profile, hijack_operator_browser, agent)?;
    match b {
        Browser::Profile(_) => Err("browser profile commands must run locally".into()),
        Browser::Setup { .. } => Err("browser setup must run locally".into()),
        Browser::Status => c.get("browser/status").await,
        Browser::Tabs { timeout_ms } => {
            let body = payload(
                "tabs",
                None,
                None,
                None,
                None,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            c.post("browser/command", body).await
        }
        Browser::Dom {
            tab,
            selector,
            max_chars,
            timeout_ms,
        } => {
            let body = payload(
                "dom",
                *tab,
                None,
                selector.as_deref(),
                *max_chars,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            c.post("browser/command", body).await
        }
        Browser::Console { tab, timeout_ms } => {
            let body = payload(
                "console",
                *tab,
                None,
                None,
                None,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            c.post("browser/command", body).await
        }
        Browser::Network { tab, timeout_ms } => {
            let body = payload(
                "network",
                *tab,
                None,
                None,
                None,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            c.post("browser/command", body).await
        }
        Browser::Screenshot {
            tab,
            out,
            timeout_ms,
        } => {
            let body = payload(
                "screenshot",
                *tab,
                None,
                None,
                None,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            let reply = c.post("browser/command", body).await?;
            match out {
                Some(path) => save_screenshot(reply, path),
                None => Ok(reply),
            }
        }
        Browser::Reload { tab, timeout_ms } => {
            let body = payload(
                "reload",
                *tab,
                None,
                None,
                None,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            c.post("browser/command", body).await
        }
        Browser::Navigate {
            url,
            tab,
            timeout_ms,
        } => {
            let body = payload(
                "navigate",
                *tab,
                Some(url),
                None,
                None,
                *timeout_ms,
                profile,
                hijack_operator_browser,
            );
            c.post("browser/command", body).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn navigate() -> Browser {
        Browser::Navigate {
            url: "https://example.test".into(),
            tab: None,
            timeout_ms: None,
        }
    }

    fn reload() -> Browser {
        Browser::Reload {
            tab: None,
            timeout_ms: None,
        }
    }

    #[test]
    fn agent_mutations_on_shared_bridge_are_refused() {
        for command in [navigate(), reload()] {
            assert_eq!(
                guard(&command, None, false, true).unwrap_err().to_string(),
                HIJACK_MESSAGE
            );
        }
    }

    #[test]
    fn operator_profile_and_hijack_bypass_guard() {
        assert!(guard(&navigate(), None, false, false).is_ok());
        assert!(guard(&navigate(), Some("demo"), false, true).is_ok());
        assert!(guard(&navigate(), None, true, true).is_ok());
    }

    #[test]
    fn agent_read_only_commands_remain_allowed() {
        for command in [
            Browser::Status,
            Browser::Tabs { timeout_ms: None },
            Browser::Dom {
                tab: None,
                selector: None,
                max_chars: None,
                timeout_ms: None,
            },
            Browser::Console {
                tab: None,
                timeout_ms: None,
            },
            Browser::Network {
                tab: None,
                timeout_ms: None,
            },
            Browser::Screenshot {
                tab: None,
                out: None,
                timeout_ms: None,
            },
        ] {
            assert!(guard(&command, None, false, true).is_ok());
        }
    }
}
