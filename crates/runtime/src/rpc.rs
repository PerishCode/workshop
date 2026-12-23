use super::*;
use sha2::{Digest, Sha256};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, ChildStderr, ChildStdin, ChildStdout, Command},
    task::{AbortHandle, JoinHandle},
};
#[derive(Clone)]
pub struct Activity {
    last: Arc<Mutex<tokio::time::Instant>>,
    events: broadcast::Sender<RuntimeEvent>,
    lease_id: LeaseId,
}
impl Activity {
    pub fn touch(&self) {
        *self.last.lock().unwrap() = tokio::time::Instant::now();
    }
    pub fn pulse(&self) {
        self.touch();
        let _ = self.events.send(RuntimeEvent::Heartbeat {
            lease_id: self.lease_id,
            at: OffsetDateTime::now_utc(),
        });
    }
    pub async fn idle(&self, duration: Duration) {
        loop {
            let deadline = *self.last.lock().unwrap() + duration;
            if deadline <= tokio::time::Instant::now() {
                return;
            }
            tokio::time::sleep_until(deadline).await;
        }
    }
}

pub struct Rpc {
    child: Child,
    input: mpsc::Sender<Value>,
    pub output: mpsc::Receiver<Value>,
    tail: Arc<Mutex<Vec<u8>>>,
    tasks: Vec<JoinHandle<()>>,
    next: u64,
    pub activity: Activity,
}

impl Drop for Rpc {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort()
        }
    }
}

async fn read_stderr(mut stderr: ChildStderr, activity: Activity, buffer: Arc<Mutex<Vec<u8>>>) {
    let mut chunk = [0; 4096];
    while let Ok(n @ 1..) = stderr.read(&mut chunk).await {
        activity.pulse();
        let mut bytes = buffer.lock().unwrap();
        bytes.extend_from_slice(&chunk[..n]);
        let excess = bytes.len().saturating_sub(4096);
        bytes.drain(..excess);
    }
}

async fn flush_line(line: &mut Vec<u8>, frames: &mpsc::Sender<Value>) -> bool {
    if line.iter().all(u8::is_ascii_whitespace) {
        line.clear();
        return true;
    }
    let Ok(frame) = serde_json::from_slice(line) else {
        line.clear();
        return true;
    };
    line.clear();
    frames.send(frame).await.is_ok()
}

async fn read_stdout(mut stdout: ChildStdout, activity: Activity, frames: mpsc::Sender<Value>) {
    let mut chunk = [0; 8192];
    let mut line = Vec::new();
    while let Ok(n @ 1..) = stdout.read(&mut chunk).await {
        activity.pulse();
        for part in chunk[..n].split_inclusive(|b| *b == b'\n') {
            line.extend_from_slice(part);
            if line.len() > 32 * 1024 * 1024 {
                return;
            }
            if part.ends_with(b"\n") && !flush_line(&mut line, &frames).await {
                return;
            }
        }
    }
    if !line.is_empty() {
        let _ = flush_line(&mut line, &frames).await;
    }
}

async fn write_stdin(mut stdin: ChildStdin, mut writes: mpsc::Receiver<Value>, abort: AbortHandle) {
    while let Some(message) = writes.recv().await {
        let mut bytes = serde_json::to_vec(&message).unwrap();
        bytes.push(b'\n');
        if stdin.write_all(&bytes).await.is_err() || stdin.flush().await.is_err() {
            abort.abort();
            break;
        }
    }
}

fn env_blocked(kind: HarnessKind, key: &str) -> bool {
    let k = key.to_ascii_uppercase();
    if (k.starts_with("WORKSHOP_") && k != "WORKSHOP_LARK_CLI_SHIM")
        || k == "CLAUDECODE"
        || k.starts_with("CLAUDE_CODE_")
        || k.starts_with("ANTIGRAVITY_")
        || k.starts_with("AGY_")
        || k.starts_with("GEMINI_CLI_")
        || matches!(k.as_str(), "CODEX_THREAD_ID" | "CODEX_CI" | "CODEX_SHELL")
        || k.starts_with("CODEX_SANDBOX")
        || k.starts_with("CODEX_MANAGED_BY_")
    {
        return true;
    }
    match kind {
        HarnessKind::Codex => k == "GEMINI_API_KEY",
        HarnessKind::Antigravity => k == "OPENAI_API_KEY" || k.starts_with("CODEX_"),
        HarnessKind::Pi => {
            k == "OPENAI_API_KEY"
                || k == "OPENAI_BASE_URL"
                || k == "ANTHROPIC_API_KEY"
                || k == "ANTHROPIC_BASE_URL"
                || k == "GEMINI_API_KEY"
                || k == "DEEPSEEK_API_KEY"
                || k.starts_with("CODEX_")
                || k.starts_with("PI_CODING_AGENT_")
        }
    }
}

fn is_opt_out(value: &str) -> bool {
    let trimmed = value.trim();
    trimmed == "0" || trimmed.eq_ignore_ascii_case("false")
}

fn state_dir_from_adapter(adapter: &Adapter) -> Option<PathBuf> {
    let dir = match adapter {
        Adapter::Antigravity(config) if config.base_dir.file_name() == Some(OsStr::new("agy")) => {
            config.base_dir.parent()
        }
        Adapter::Pi(config) if config.base_dir.file_name() == Some(OsStr::new("pi")) => {
            config.base_dir.parent()
        }
        Adapter::Codex(config) => config
            .provider
            .as_ref()
            .and_then(|p| p.home_dir.parent())
            .and_then(Path::parent),
        _ => return None,
    }?;
    if dir.file_name() == Some(OsStr::new("runtime")) {
        dir.parent().map(Path::to_path_buf)
    } else {
        None
    }
}

pub(crate) fn resolve_state_dir(spec: &SpawnSpec, env_state_dir: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = state_dir_from_adapter(&spec.adapter) {
        return Some(dir);
    }
    if let Some(parent) = spec.ca_cert.parent().filter(|p| !p.as_os_str().is_empty()) {
        return Some(parent.to_path_buf());
    }
    if let Some(dir) = env_state_dir.map(str::trim).filter(|s| !s.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::home_dir().map(|home| home.join(".local/state/workshop"))
}

fn cargo_repo_root(spec: &SpawnSpec) -> Option<PathBuf> {
    let cwd_has = spec.cwd.join("Cargo.toml").is_file();
    if let Some(repo_root) = &spec.repo_root
        && (repo_root.join("Cargo.toml").is_file() || cwd_has)
    {
        return Some(
            repo_root
                .canonicalize()
                .unwrap_or_else(|_| repo_root.clone()),
        );
    }
    if cwd_has {
        return Some(spec.cwd.canonicalize().unwrap_or_else(|_| spec.cwd.clone()));
    }
    None
}

fn shared_cargo_target(
    spec: &SpawnSpec,
    profile_target_set: bool,
    profile_opt_out: Option<&str>,
    env_target: Option<&str>,
    env_opt_out: Option<&str>,
    env_state_dir: Option<&str>,
) -> Option<PathBuf> {
    let target_set = profile_target_set || env_target.is_some_and(|value| !value.trim().is_empty());
    if target_set {
        return None;
    }
    if env_opt_out.or(profile_opt_out).is_some_and(is_opt_out) {
        return None;
    }
    let repo = cargo_repo_root(spec)?;
    let state_dir = resolve_state_dir(spec, env_state_dir)?;
    let digest = hex::encode(Sha256::digest(repo.to_string_lossy().as_bytes()));
    Some(state_dir.join("cache").join("cargo").join(&digest[..12]))
}

impl Rpc {
    pub fn launch(
        mut command: Command,
        spec: &SpawnSpec,
        events: broadcast::Sender<RuntimeEvent>,
    ) -> Result<Self> {
        let lease_id = spec.lease_id;
        for (key, _) in std::env::vars_os() {
            if key
                .to_str()
                .is_some_and(|name| env_blocked(spec.kind(), name))
            {
                command.env_remove(&key);
            }
        }
        let profile = match &spec.adapter {
            Adapter::Antigravity(config) => {
                profile::resolve_role(spec.kind(), config.compact_default.as_deref())
            }
            _ => profile::resolve(spec.kind()),
        };
        for (key, (value, _)) in &profile {
            command.env(key, value);
        }
        let profile_target_set = profile
            .get("CARGO_TARGET_DIR")
            .is_some_and(|(v, _)| !v.trim().is_empty());
        let profile_opt_out = profile
            .get("WORKSHOP_SHARED_CARGO_TARGET")
            .map(|(v, _)| v.as_str());
        let env_target = std::env::var("CARGO_TARGET_DIR").ok();
        let env_opt_out = std::env::var("WORKSHOP_SHARED_CARGO_TARGET").ok();
        let env_state_dir = std::env::var("WORKSHOP_STATE_DIR").ok();
        if let Some(target_dir) = shared_cargo_target(
            spec,
            profile_target_set,
            profile_opt_out,
            env_target.as_deref(),
            env_opt_out.as_deref(),
            env_state_dir.as_deref(),
        ) {
            fs::create_dir_all(&target_dir)?;
            command.env("CARGO_TARGET_DIR", &target_dir);
        }
        if let Adapter::Codex(CodexConfig {
            provider: Some(provider),
            ..
        }) = &spec.adapter
        {
            command.env_remove("OPENAI_API_KEY");
            command.env_remove("OPENAI_BASE_URL");
            command.env("CODEX_HOME", &provider.home_dir);
            command.env("WORKSHOP_CODEX_API_KEY", &provider.api_key);
        }
        if let Adapter::Pi(PiConfig {
            provider: Some(provider),
            ..
        }) = &spec.adapter
        {
            command.env_remove("OPENAI_API_KEY");
            command.env_remove("ANTHROPIC_API_KEY");
            command.env("WORKSHOP_PI_API_KEY", &provider.api_key);
        }
        command
            .current_dir(&spec.cwd)
            .env("WORKSHOP_API_URL", &spec.api_url)
            .env("WORKSHOP_LEASE_TOKEN", &spec.lease_token)
            .env("WORKSHOP_CA_CERT", &spec.ca_cert)
            .env("WORKSHOP_LEASE_ID", lease_id.to_string())
            .env("WORKSHOP_AGENT_ID", spec.agent_id.to_string())
            .env("WORKSHOP_GROUP_ID", spec.group_id.to_string())
            .env("WORKSHOP_AGENT_NAME", &spec.agent_name);
        if let Some(template_id) = spec.template_id {
            command.env("WORKSHOP_TEMPLATE_ID", template_id.to_string());
        }
        if let Some(repo_root) = &spec.repo_root {
            command.env("WORKSHOP_REPO_ROOT", repo_root);
        }
        if let Some(base_branch) = spec.base_branch.as_deref().filter(|s| !s.is_empty()) {
            command.env("WORKSHOP_BASE_BRANCH", base_branch);
        }
        if let Some(worktree_root) = &spec.worktree_root {
            command.env("WORKSHOP_WORKTREE_ROOT", worktree_root);
        }
        if let Some(worktree_branch) = spec.worktree_branch.as_deref().filter(|s| !s.is_empty()) {
            command.env("WORKSHOP_WORKTREE_BRANCH", worktree_branch);
        }
        if let Some(thread_ref) = spec.thread_ref.as_deref().filter(|s| !s.is_empty()) {
            command.env("WORKSHOP_THREAD_REF", thread_ref);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        let (input, writes) = mpsc::channel::<Value>(1024);
        let (frames, output) = mpsc::channel(256);
        let activity = Activity {
            events,
            lease_id,
            last: Arc::new(Mutex::new(tokio::time::Instant::now())),
        };
        let tail = Arc::new(Mutex::new(Vec::new()));
        let errors = tokio::spawn(read_stderr(stderr, activity.clone(), tail.clone()));
        let reader = tokio::spawn(read_stdout(stdout, activity.clone(), frames));
        let abort = reader.abort_handle();
        let writer = tokio::spawn(write_stdin(stdin, writes, abort));
        Ok(Self {
            child,
            input,
            output,
            tail,
            tasks: vec![errors, reader, writer],
            next: 0,
            activity,
        })
    }

    pub fn send(&self, message: Value) -> Result<()> {
        self.input
            .try_send(message)
            .map_err(|_| io::Error::other("runtime input unavailable"))
    }

    pub fn next_id(&mut self) -> String {
        self.next += 1;
        format!("req-{}", self.next)
    }

    pub fn request(&mut self, method: &str, params: Value) -> Result<u64> {
        self.next += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params}))?;
        Ok(self.next)
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<()> {
        self.send(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }

    pub fn reply(&self, id: &Value, result: Value) -> Result<()> {
        self.send(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    pub fn fail(&self, id: &Value, code: i64, message: impl AsRef<str>) -> Result<()> {
        self.send(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message.as_ref()}}))
    }

    pub async fn close(&mut self) -> String {
        let _ = self.child.kill().await;
        let _ = tokio::time::timeout(Duration::from_millis(100), &mut self.tasks[0]).await;
        String::from_utf8_lossy(&self.tail.lock().unwrap()).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_blocklist() {
        for key in [
            "WORKSHOP_ADMIN_TOKEN",
            "WORKSHOP_STATE_DIR",
            "WORKSHOP_LEASE_TOKEN",
            "CLAUDECODE",
            "CLAUDE_CODE_SESSION",
            "ANTIGRAVITY_API",
            "AGY_SESSION",
            "GEMINI_CLI_MODE",
            "CODEX_THREAD_ID",
            "CODEX_SANDBOX_NETWORK_DISABLED",
            "CODEX_MANAGED_BY_NPM",
        ] {
            assert!(env_blocked(HarnessKind::Codex, key), "{key}");
            assert!(env_blocked(HarnessKind::Antigravity, key), "{key}");
        }
        assert!(env_blocked(HarnessKind::Codex, "GEMINI_API_KEY"));
        assert!(!env_blocked(HarnessKind::Codex, "OPENAI_API_KEY"));
        assert!(!env_blocked(HarnessKind::Codex, "CODEX_HOME"));
        assert!(env_blocked(HarnessKind::Antigravity, "OPENAI_API_KEY"));
        assert!(env_blocked(HarnessKind::Antigravity, "CODEX_HOME"));
        assert!(!env_blocked(HarnessKind::Antigravity, "GEMINI_API_KEY"));
        for keep in [
            "PATH",
            "HOME",
            "SSH_AUTH_SOCK",
            "HTTPS_PROXY",
            "CARGO_HOME",
            "CUSTOM_DEV_VAR",
        ] {
            assert!(!env_blocked(HarnessKind::Codex, keep), "{keep}");
            assert!(!env_blocked(HarnessKind::Antigravity, keep), "{keep}");
        }
    }

    fn test_spec(state_dir: &Path, cwd: &Path, repo_root: Option<PathBuf>) -> SpawnSpec {
        SpawnSpec {
            agent_id: AgentId::new(),
            group_id: GroupId::new(),
            template_id: None,
            tags: Vec::new(),
            model: "mock".into(),
            agent_name: "worker".into(),
            lease_id: LeaseId::new(),
            lease_token: "token".into(),
            api_url: "https://127.0.0.1:1".into(),
            ca_cert: state_dir.join("ca.pem"),
            cwd: cwd.to_path_buf(),
            repo_root,
            base_branch: Some("main".into()),
            worktree_root: None,
            worktree_branch: None,
            root_secretary_leader: false,
            thread_ref: None,
            fork_from_thread: None,
            system_prompt: None,
            context: None,
            cancel_grace: Duration::from_secs(1),
            adapter: Adapter::Antigravity(AgyConfig {
                base_dir: state_dir.join("runtime").join("agy"),
                ..Default::default()
            }),
        }
    }

    #[test]
    fn shared_cargo_target_injects_per_repo_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let (state, repo, wt) = (
            tmp.path().join("s"),
            tmp.path().join("r"),
            tmp.path().join("w"),
        );
        for d in [&state, &repo, &wt] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        let spec = test_spec(&state, &wt, Some(repo.clone()));
        let dir = shared_cargo_target(&spec, false, None, None, None, None).unwrap();
        assert_eq!(dir.parent(), Some(state.join("cache/cargo").as_path()));
        let hash = dir.file_name().unwrap().to_str().unwrap();
        assert!(hash.len() == 12 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
        let same = test_spec(&state, &repo, Some(repo.clone()));
        assert_eq!(
            shared_cargo_target(&same, false, None, None, None, None).unwrap(),
            dir
        );
    }

    #[test]
    fn shared_cargo_target_respects_opt_out_and_existing_env() {
        let tmp = tempfile::tempdir().unwrap();
        let (state, repo, plain) = (
            tmp.path().join("s"),
            tmp.path().join("r"),
            tmp.path().join("p"),
        );
        for d in [&repo, &plain] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        let spec = test_spec(&state, &repo, Some(repo.clone()));
        assert!(shared_cargo_target(&spec, false, None, Some("/custom"), None, None).is_none());
        assert!(shared_cargo_target(&spec, true, None, None, None, None).is_none());
        for off in ["0", "false", "FALSE"] {
            assert!(shared_cargo_target(&spec, false, None, None, Some(off), None).is_none());
        }
        assert!(shared_cargo_target(&spec, false, Some("0"), None, None, None).is_none());
        assert!(shared_cargo_target(&spec, false, None, None, Some("1"), None).is_some());
        let non_rust = test_spec(&state, &plain, None);
        assert!(shared_cargo_target(&non_rust, false, None, None, None, None).is_none());
    }
}
