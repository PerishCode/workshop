use crate::engine::Cancel;
use crate::types::ToolSpec;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const MAX_CAPTURE: usize = 256 * 1024;
const KILL_GRACE: Duration = Duration::from_millis(300);

pub fn spec() -> ToolSpec {
    ToolSpec {
        name: "bash".into(),
        description: "Run a shell command inside an isolated process group in the workspace."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "command": { "type": "string" },
                "timeout_secs": { "type": "integer", "minimum": 1, "maximum": 600 }
            },
            "required": ["command"]
        }),
    }
}

pub async fn execute(
    cwd: &Path,
    default_timeout: Duration,
    cancel: &Cancel,
    args: &Value,
) -> (String, bool) {
    let Some(script) = args["command"].as_str().filter(|s| !s.trim().is_empty()) else {
        return ("bash requires non-empty 'command'".into(), true);
    };
    let timeout = args["timeout_secs"]
        .as_u64()
        .map(|s| Duration::from_secs(s.clamp(1, 600)))
        .unwrap_or(default_timeout);
    run_shell(cwd, script, timeout, cancel).await
}

pub async fn run_shell(
    cwd: &Path,
    script: &str,
    timeout: Duration,
    cancel: &Cancel,
) -> (String, bool) {
    if cancel.is_cancelled() {
        return ("command cancelled".into(), true);
    }
    let mut cmd = Command::new("/bin/sh");
    cmd.arg("-c")
        .arg(script)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(err) => return (format!("failed to spawn command: {err}"), true),
    };
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_task = tokio::spawn(drain_pipe(stdout));
    let err_task = tokio::spawn(drain_pipe(stderr));
    let wait_res = tokio::select! {
        _ = cancel.cancelled() => {
            terminate_group(pid, &mut child).await;
            return ("command cancelled (process group terminated)".into(), true);
        }
        res = tokio::time::timeout(timeout, child.wait()) => res,
    };
    let status = match wait_res {
        Ok(Ok(s)) => s,
        Ok(Err(err)) => {
            terminate_group(pid, &mut child).await;
            return (format!("command wait failed: {err}"), true);
        }
        Err(_) => {
            terminate_group(pid, &mut child).await;
            let msg = format!(
                "command timed out after {}s (process group terminated)",
                timeout.as_secs()
            );
            return (msg, true);
        }
    };
    let out = out_task.await.unwrap_or_default();
    let err = err_task.await.unwrap_or_default();
    let body = format_output(&out, &err, status.code());
    (body, !status.success())
}

async fn drain_pipe<R: tokio::io::AsyncRead + Unpin>(pipe: Option<R>) -> String {
    let Some(mut reader) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Ok(n @ 1..) = reader.read(&mut chunk).await {
        let keep = MAX_CAPTURE.saturating_sub(buf.len());
        if keep > 0 {
            buf.extend_from_slice(&chunk[..n.min(keep)]);
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn format_output(stdout: &str, stderr: &str, code: Option<i32>) -> String {
    let mut parts = Vec::new();
    if !stdout.is_empty() {
        parts.push(stdout.trim_end_matches('\n').to_string());
    }
    if !stderr.is_empty() {
        parts.push(format!("[stderr]\n{}", stderr.trim_end_matches('\n')));
    }
    if parts.is_empty() {
        return format!("(exit code {})", code.unwrap_or(-1));
    }
    if code.is_some_and(|c| c != 0) {
        parts.push(format!("[exit code {}]", code.unwrap_or(-1)));
    }
    parts.join("\n")
}

async fn terminate_group(pid: Option<u32>, child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(raw_pid) = pid {
        send_group_signal(raw_pid, libc::SIGTERM);
        if tokio::time::timeout(KILL_GRACE, child.wait()).await.is_ok() {
            return;
        }
        send_group_signal(raw_pid, libc::SIGKILL);
    }
    let _ = child.kill().await;
    let _ = tokio::time::timeout(Duration::from_millis(200), child.wait()).await;
}

#[cfg(unix)]
fn send_group_signal(pid: u32, sig: i32) {
    let pgid = -(pid as i32);
    if pgid < -1 {
        unsafe {
            libc::kill(pgid, sig);
        }
    }
}
