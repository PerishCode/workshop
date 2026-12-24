use crate::session::compact::{DEFAULT_SPILL_BYTES, DEFAULT_SPILL_LINES};
use crate::types::{Config, DEFAULT_SAFETY_RATIO, Effort, HarnessError, ProviderConfig, WireApi};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

#[derive(Clone, Debug, Default)]
pub struct Args {
    pub agent_dir: Option<PathBuf>,
    pub session_dir: Option<PathBuf>,
    pub session: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub thinking: Option<Effort>,
    pub append_prompt: Option<String>,
}

#[derive(Clone, Debug)]
pub enum CliAction {
    Version,
    Help,
    Rpc(Args),
}

pub fn parse_args(raw: &[String]) -> Result<CliAction, HarnessError> {
    let mut args = Args::default();
    let mut idx = 0;
    while idx < raw.len() {
        let flag = raw[idx].as_str();
        match flag {
            "--version" | "-V" => return Ok(CliAction::Version),
            "--help" | "-h" => return Ok(CliAction::Help),
            "--rpc" | "--no-extensions" | "--no-mcp" => {}
            "--mode" => check_rpc_mode(&next_val(raw, &mut idx, flag)?)?,
            "--agent-dir" => args.agent_dir = Some(PathBuf::from(next_val(raw, &mut idx, flag)?)),
            "--session-dir" => {
                args.session_dir = Some(PathBuf::from(next_val(raw, &mut idx, flag)?))
            }
            "--session" => args.session = Some(next_val(raw, &mut idx, flag)?),
            "--provider" => args.provider = Some(next_val(raw, &mut idx, flag)?),
            "--model" => args.model = Some(next_val(raw, &mut idx, flag)?),
            "--thinking" => args.thinking = Effort::parse(&next_val(raw, &mut idx, flag)?),
            "--append-system-prompt" => args.append_prompt = Some(next_val(raw, &mut idx, flag)?),
            "--tools" => {
                let _ = next_val(raw, &mut idx, flag)?;
            }
            other if other.starts_with("--") => {
                return Err(bad_arg(format!("unknown flag: {other}")));
            }
            _ => {}
        }
        idx += 1;
    }
    Ok(CliAction::Rpc(args))
}

fn check_rpc_mode(mode: &str) -> Result<(), HarnessError> {
    if mode == "rpc" {
        return Ok(());
    }
    Err(bad_arg(format!("unsupported mode: {mode}")))
}

fn next_val(raw: &[String], idx: &mut usize, flag: &str) -> Result<String, HarnessError> {
    *idx += 1;
    raw.get(*idx)
        .cloned()
        .ok_or_else(|| bad_arg(format!("missing value for {flag}")))
}

pub fn load_config(args: &Args) -> Result<Config, HarnessError> {
    let cwd = env::current_dir()?;
    let base_dir = args
        .agent_dir
        .clone()
        .or_else(|| {
            args.session_dir
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
        })
        .unwrap_or_else(|| cwd.join(".lathe"));
    let (provider, model, context_limit, max_output_tokens) = resolve_provider(&base_dir, args)?;
    let system_prompt = resolve_prompt(&base_dir, args.append_prompt.as_deref());
    let agent_id = env_string("WORKSHOP_AGENT_ID").unwrap_or_else(|| "local-agent".into());
    let group_id = env_string("WORKSHOP_GROUP_ID").unwrap_or_else(|| "local-group".into());
    let lease_id = env_string("WORKSHOP_LEASE_ID").unwrap_or_else(|| agent_id.clone());
    let api_url = env_string("WORKSHOP_API_URL").unwrap_or_default();
    let lease_token = env_string("WORKSHOP_LEASE_TOKEN").unwrap_or_default();
    let ca_cert = env_string("WORKSHOP_CA_CERT")
        .map(PathBuf::from)
        .unwrap_or_default();
    let compact_threshold = env_compact_threshold();
    Ok(Config {
        agent_id,
        lease_id,
        group_id,
        agent_name: env_string("WORKSHOP_AGENT_NAME").unwrap_or_else(|| "lathe".into()),
        tags: Vec::new(),
        template_hint: env_string("WORKSHOP_TEMPLATE"),
        model,
        effort: args.thinking,
        provider,
        system_prompt,
        cwd,
        repo_root: env_string("WORKSHOP_REPO_ROOT").map(PathBuf::from),
        worktree_root: env_string("WORKSHOP_WORKTREE_ROOT").map(PathBuf::from),
        worktree_branch: env_string("WORKSHOP_WORKTREE_BRANCH"),
        base_dir,
        thread_ref: args.session.clone(),
        fork_from_thread: None,
        api_url,
        lease_token,
        ca_cert,
        context_limit,
        max_output_tokens,
        compact_threshold,
        safety_ratio: DEFAULT_SAFETY_RATIO,
        max_retries: 4,
        stall_timeout: Duration::from_secs(120),
        cancel_grace: Duration::from_secs(3),
        tool_timeout: Duration::from_secs(120),
        spill_bytes: DEFAULT_SPILL_BYTES,
        spill_lines: DEFAULT_SPILL_LINES,
    })
}

fn resolve_provider(
    base_dir: &Path,
    args: &Args,
) -> Result<(ProviderConfig, String, u64, u32), HarnessError> {
    let file = base_dir.join("models.json");
    if file.is_file() {
        let raw = fs::read_to_string(&file)?;
        let parsed: Value = serde_json::from_str(&raw)
            .map_err(|e| HarnessError::Protocol(format!("invalid models.json: {e}")))?;
        return from_models_json(&parsed, args);
    }
    let api_key = env_string("WORKSHOP_PI_API_KEY")
        .or_else(|| env_string("OPENAI_API_KEY"))
        .or_else(|| env_string("ANTHROPIC_API_KEY"))
        .unwrap_or_default();
    let base_url = env_string("LATHE_BASE_URL")
        .or_else(|| env_string("OPENAI_BASE_URL"))
        .unwrap_or_else(|| "https://api.openai.com/v1".into());
    let wire_api = parse_wire_api(
        env_string("LATHE_WIRE_API")
            .as_deref()
            .unwrap_or("openai-completions"),
    );
    let model = args
        .model
        .clone()
        .or_else(|| env_string("LATHE_MODEL"))
        .unwrap_or_else(|| "gpt-4o-mini".into());
    Ok((
        ProviderConfig {
            base_url,
            wire_api,
            api_key,
        },
        model,
        128_000,
        16_384,
    ))
}

fn from_models_json(
    parsed: &Value,
    args: &Args,
) -> Result<(ProviderConfig, String, u64, u32), HarnessError> {
    let providers = parsed["providers"]
        .as_object()
        .ok_or_else(|| HarnessError::Protocol("models.json missing providers".into()))?;
    let entry = if let Some(name) = args.provider.as_deref() {
        providers.get(name)
    } else {
        providers
            .get("workshop")
            .or_else(|| providers.values().next())
    }
    .ok_or_else(|| HarnessError::Protocol("provider not found in models.json".into()))?;
    let base_url = entry["baseUrl"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| HarnessError::Protocol("provider missing baseUrl".into()))?
        .to_string();
    let wire_api = parse_wire_api(entry["api"].as_str().unwrap_or("openai-completions"));
    let raw_key = entry["apiKey"].as_str().unwrap_or_default();
    let api_key = expand_env_secret(raw_key);
    let models = entry["models"].as_array();
    let picked = models.and_then(|list| {
        if let Some(target) = args.model.as_deref() {
            list.iter().find(|m| m["id"].as_str() == Some(target))
        } else {
            None
        }
        .or_else(|| list.first())
    });
    let model = args
        .model
        .clone()
        .or_else(|| picked.and_then(|m| m["id"].as_str().map(String::from)))
        .ok_or_else(|| HarnessError::Protocol("provider missing model id".into()))?;
    let context_limit = picked
        .and_then(|m| m["contextWindow"].as_u64())
        .unwrap_or_else(|| default_context_limit(&model));
    let max_output_tokens = picked
        .and_then(|m| m["maxTokens"].as_u64())
        .map(|n| n as u32)
        .unwrap_or(16_384);
    Ok((
        ProviderConfig {
            base_url,
            wire_api,
            api_key,
        },
        model,
        context_limit,
        max_output_tokens,
    ))
}

fn default_context_limit(model: &str) -> u64 {
    let lower = model.to_ascii_lowercase();
    if lower.contains("gemini-3") || lower.contains("gemini-4") {
        1_000_000
    } else {
        128_000
    }
}

fn parse_wire_api(raw: &str) -> WireApi {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openai-responses" | "responses" => WireApi::Responses,
        "anthropic-messages" | "anthropic" => WireApi::Anthropic,
        _ => WireApi::Chat,
    }
}

fn expand_env_secret(raw: &str) -> String {
    if let Some(name) = raw.strip_prefix('$') {
        let key = name.trim_matches(|c| c == '{' || c == '}');
        return env::var(key).unwrap_or_default();
    }
    raw.to_string()
}

fn resolve_prompt(base_dir: &Path, arg: Option<&str>) -> String {
    if let Some(value) = arg.filter(|s| !s.trim().is_empty()) {
        let path = Path::new(value);
        if path.is_file() {
            return fs::read_to_string(path).unwrap_or_default();
        }
        return value.to_string();
    }
    let primer = base_dir.join("primer.md");
    if primer.is_file() {
        return fs::read_to_string(primer).unwrap_or_default();
    }
    String::new()
}

fn env_string(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.trim().is_empty())
}

fn env_compact_threshold() -> u64 {
    for key in [
        "LATHE_COMPACT_THRESHOLD",
        "WORKSHOP_PI_COMPACT_THRESHOLD",
        "PI_AUTO_COMPACT_THRESHOLD",
    ] {
        if let Some(val) = env_string(key).and_then(|s| parse_tokens(&s)) {
            return val;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::default_context_limit;

    #[test]
    fn gemini_models_default_to_one_million_tokens() {
        assert_eq!(default_context_limit("gemini-4-neon"), 1_000_000);
        assert_eq!(default_context_limit("gemini-4-hydrogen"), 1_000_000);
        assert_eq!(default_context_limit("GEMINI-3-pro"), 1_000_000);
        assert_eq!(default_context_limit("deepseek-chat"), 128_000);
    }
}

pub fn parse_tokens(raw: &str) -> Option<u64> {
    let trimmed = raw.trim().to_ascii_uppercase();
    if let Some(num) = trimmed.strip_suffix('K') {
        return num
            .trim()
            .parse::<u64>()
            .ok()
            .map(|n| n.saturating_mul(1000));
    }
    if let Some(num) = trimmed.strip_suffix('M') {
        return num
            .trim()
            .parse::<u64>()
            .ok()
            .map(|n| n.saturating_mul(1_000_000));
    }
    trimmed.parse::<u64>().ok()
}

fn bad_arg(message: String) -> HarnessError {
    HarnessError::BadRequest {
        status: 400,
        message,
    }
}
