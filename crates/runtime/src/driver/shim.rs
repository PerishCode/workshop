use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use tokio::process::Command;

pub const SHIM_ENV: &str = "WORKSHOP_LARK_CLI_SHIM";
pub const LARK_SHIM: &str = "lark-cli";
pub const WRANGLER_SHIM: &str = "wrangler";
pub const CF_SHIM: &str = "cf";

const LARK_SCRIPT: &str = r#"#!/bin/sh
mode="${WORKSHOP_LARK_CLI_SHIM:-block_writes}"
block() {
  echo "error: lark-cli blocked by workshop shim ($1); use 'workshop channel feishu' or escalate to Secretary" >&2
  exit 126
}
[ "$mode" = "block_all" ] && block "mode=block_all"
is_write_verb() {
  case "$1" in
    create|update|append|delete|remove|upload|mkdir|move|copy|patch|put|post|write|set|add|permissions|share|transfer|send|reply|edit|react|pin|unpin|forward|merge_forward|urgent|token|export|login|logout|refresh|revoke) return 0 ;;
  esac
  return 1
}
has_write_verb() {
  t=$(printf '%s' "$1" | tr '[:upper:]' '[:lower:]' | tr '._:+/-' '      ')
  for part in $t; do
    is_write_verb "$part" && return 0
  done
  return 1
}
check_as=0; check_method=0; is_api=0; is_auth=0; pos=0
for arg in "$@"; do
  if [ "$check_as" = "1" ]; then
    low=$(printf '%s' "$arg" | tr '[:upper:]' '[:lower:]')
    [ "$low" = "user" ] && block "--as user forbidden"
    check_as=0; continue
  fi
  if [ "$check_method" = "1" ]; then
    up=$(printf '%s' "$arg" | tr '[:lower:]' '[:upper:]')
    case "$up" in POST|PUT|PATCH|DELETE) block "api method $up forbidden" ;; esac
    check_method=0; continue
  fi
  case "$arg" in
    --as) check_as=1; continue ;;
    --as=*) val=$(printf '%s' "${arg#--as=}" | tr '[:upper:]' '[:lower:]'); [ "$val" = "user" ] && block "--as=user forbidden"; continue ;;
    -X|--method) check_method=1; continue ;;
    -X*) up=$(printf '%s' "${arg#-X}" | tr '[:lower:]' '[:upper:]'); case "$up" in POST|PUT|PATCH|DELETE) block "api method $up forbidden" ;; esac; continue ;;
    --method=*) up=$(printf '%s' "${arg#--method=}" | tr '[:lower:]' '[:upper:]'); case "$up" in POST|PUT|PATCH|DELETE) block "api method $up forbidden" ;; esac; continue ;;
    -d|--data|--data=*|--data-raw|--data-raw=*|--data-binary|--data-binary=*) [ "$is_api" = "1" ] && block "api request body forbidden"; continue ;;
    -*) continue ;;
  esac
  pos=$((pos + 1))
  low=$(printf '%s' "$arg" | tr '[:upper:]' '[:lower:]')
  if [ "$pos" = "1" ]; then
    case "$low" in api) is_api=1 ;; auth|config) is_auth=1 ;; esac
  fi
  if [ "$is_auth" = "1" ] && [ "$pos" -ge 2 ]; then
    case "$low" in token|export|login|logout|refresh|revoke|set) block "auth/config write forbidden" ;; esac
  fi
  if [ "$is_api" = "0" ] && [ "$pos" -le 3 ] && has_write_verb "$arg"; then
    block "write subcommand forbidden: $arg"
  fi
done
self_dir=$(cd "$(dirname "$0")" && pwd)
old_ifs="$IFS"; IFS=":"
for dir in $PATH; do
  [ -z "$dir" ] && continue
  cand_dir=$(cd "$dir" 2>/dev/null && pwd) || continue
  [ "$cand_dir" = "$self_dir" ] && continue
  cand="$dir/lark-cli"
  if [ -f "$cand" ] && [ -x "$cand" ]; then IFS="$old_ifs"; exec "$cand" "$@"; fi
done
IFS="$old_ifs"
echo "error: lark-cli not found on PATH outside workshop shim" >&2
exit 127
"#;

const WRANGLER_SCRIPT: &str = r#"#!/bin/sh
echo "wrangler is permanently retired; use cf CLI via authorized workflow" >&2
exit 126
"#;

const CF_SCRIPT: &str = r#"#!/bin/sh
block() {
  echo "cf Token Factory / auth mutation is restricted to the root secretary leader or human operator" >&2
  exit 126
}
skip_val=0; seen_tokens=0; seen_auth=0
for arg in "$@"; do
  if [ "$skip_val" = "1" ]; then
    skip_val=0; continue
  fi
  case "$arg" in
    --profile|-c|--config|--account|--account-id|--zone|--zone-id|--format|--output|-o|--env|-e|--endpoint|--api-base) skip_val=1; continue ;;
    -*) continue ;;
  esac
  low=$(printf '%s' "$arg" | tr '[:upper:]' '[:lower:]')
  if [ "$seen_auth" = "1" ]; then
    case "$low" in
      whoami|status|list|help) seen_auth=0 ;;
      *) block ;;
    esac
    continue
  fi
  if [ "$seen_tokens" = "1" ]; then
    case "$low" in
      create|delete|update|roll|revoke) block ;;
    esac
  fi
  [ "$low" = "auth" ] && seen_auth=1
  [ "$low" = "tokens" ] && seen_tokens=1
done
self_dir=$(cd "$(dirname "$0")" && pwd)
old_ifs="$IFS"; IFS=":"
for dir in $PATH; do
  [ -z "$dir" ] && continue
  cand_dir=$(cd "$dir" 2>/dev/null && pwd) || continue
  [ "$cand_dir" = "$self_dir" ] && continue
  cand="$dir/cf"
  if [ -f "$cand" ] && [ -x "$cand" ]; then IFS="$old_ifs"; exec "$cand" "$@"; fi
done
IFS="$old_ifs"
echo "error: cf not found on PATH outside workshop shim" >&2
exit 127
"#;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn agent_dir(state_dir: &Path) -> PathBuf {
    state_dir.join("shims").join("agent")
}

pub fn chief_dir(state_dir: &Path) -> PathBuf {
    state_dir.join("shims").join("chief")
}

fn write_atomic(dir: &Path, name: &str, body: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let target = dir.join(name);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".{name}.{}.{seq}.tmp", std::process::id()));
    fs::write(&tmp, body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(&tmp, &target)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
    }
    Ok(target)
}

pub fn ensure_shims(state_dir: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let agent = agent_dir(state_dir);
    let chief = chief_dir(state_dir);
    write_atomic(&agent, LARK_SHIM, LARK_SCRIPT)?;
    write_atomic(&agent, WRANGLER_SHIM, WRANGLER_SCRIPT)?;
    write_atomic(&agent, CF_SHIM, CF_SCRIPT)?;
    write_atomic(&chief, LARK_SHIM, LARK_SCRIPT)?;
    write_atomic(&chief, WRANGLER_SHIM, WRANGLER_SCRIPT)?;
    let _ = fs::remove_file(chief.join(CF_SHIM));
    Ok((agent, chief))
}

fn build_path(
    selected: &Path,
    opposite: &Path,
    existing: Option<OsString>,
) -> io::Result<OsString> {
    let mut parts: Vec<PathBuf> = existing
        .map(|val| std::env::split_paths(&val).collect())
        .unwrap_or_default();
    parts.retain(|p| p != selected && p != opposite);
    parts.insert(0, selected.to_path_buf());
    std::env::join_paths(parts).map_err(io::Error::other)
}

pub fn apply_harness_env(
    command: &mut Command,
    state_dir: &Path,
    root_secretary_leader: bool,
) -> io::Result<PathBuf> {
    let (agent, chief) = ensure_shims(state_dir)?;
    let (selected, opposite) = if root_secretary_leader {
        (chief, agent)
    } else {
        (agent, chief)
    };
    let existing = command
        .as_std()
        .get_envs()
        .find(|(key, _)| *key == "PATH")
        .and_then(|(_, val)| val.map(OsString::from))
        .or_else(|| std::env::var_os("PATH"));
    command.env("PATH", build_path(&selected, &opposite, existing)?);
    for (key, _) in std::env::vars() {
        let upper = key.to_ascii_uppercase();
        if upper.starts_with("LARK_") || upper.starts_with("FEISHU_") {
            command.env_remove(&key);
        }
    }
    if let Some(mode) = std::env::var_os(SHIM_ENV) {
        command.env(SHIM_ENV, mode);
    }
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command as StdCommand;

    fn run_bin(bin: &Path, path_env: &str, mode: Option<&str>, args: &[&str]) -> (i32, String) {
        let mut cmd = StdCommand::new(bin);
        cmd.args(args).env("PATH", path_env);
        match mode {
            Some(value) => cmd.env(SHIM_ENV, value),
            None => cmd.env_remove(SHIM_ENV),
        };
        let out = cmd.output().unwrap();
        let code = out.status.code().unwrap_or(-1);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (code, text)
    }

    fn env_snapshot(cmd: &Command) -> Vec<(String, Option<String>)> {
        cmd.as_std()
            .get_envs()
            .map(|(k, v)| {
                let val = v.map(|item| item.to_string_lossy().into_owned());
                (k.to_string_lossy().into_owned(), val)
            })
            .collect()
    }

    fn first_path(cmd: &Command) -> Vec<PathBuf> {
        let val = cmd
            .as_std()
            .get_envs()
            .find(|(k, _)| *k == "PATH")
            .and_then(|(_, v)| v.map(|x| x.to_string_lossy().into_owned()))
            .unwrap();
        std::env::split_paths(&val).collect()
    }

    #[cfg(unix)]
    fn assert_exec(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }

    #[cfg(not(unix))]
    fn assert_exec(_path: &Path) {}

    #[test]
    fn ensure_shims_splits_agent_and_chief_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let (agent, chief) = ensure_shims(tmp.path()).unwrap();
        for name in [LARK_SHIM, WRANGLER_SHIM, CF_SHIM] {
            let p = agent.join(name);
            assert!(p.is_file(), "missing agent/{name}");
            assert_exec(&p);
        }
        assert!(chief.join(LARK_SHIM).is_file());
        assert!(chief.join(WRANGLER_SHIM).is_file());
        assert!(!chief.join(CF_SHIM).exists());
    }

    #[test]
    fn apply_harness_env_selects_dir_and_strips_creds() {
        let tmp = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("LARK_APP_SECRET", "s");
            std::env::set_var("FEISHU_TOKEN", "t");
            std::env::set_var(SHIM_ENV, "block_all");
        }
        let mut agent_cmd = Command::new("true");
        let agent = apply_harness_env(&mut agent_cmd, tmp.path(), false).unwrap();
        let agent_paths = first_path(&agent_cmd);
        assert_eq!(agent_paths[0], agent);
        assert!(!agent_paths.contains(&chief_dir(tmp.path())));
        let envs = env_snapshot(&agent_cmd);
        assert!(
            envs.iter()
                .any(|(k, v)| k == "LARK_APP_SECRET" && v.is_none())
        );
        assert!(envs.iter().any(|(k, v)| k == "FEISHU_TOKEN" && v.is_none()));
        assert!(
            envs.iter()
                .any(|(k, v)| k == SHIM_ENV && v.as_deref() == Some("block_all"))
        );
        let mut chief_cmd = Command::new("true");
        let chief = apply_harness_env(&mut chief_cmd, tmp.path(), true).unwrap();
        let chief_paths = first_path(&chief_cmd);
        assert_eq!(chief_paths[0], chief);
        assert!(!chief_paths.contains(&agent_dir(tmp.path())));
        apply_harness_env(&mut agent_cmd, tmp.path(), true).unwrap();
        let switched = first_path(&agent_cmd);
        assert_eq!(switched[0], chief);
        assert!(!switched.contains(&agent_dir(tmp.path())));
        unsafe {
            std::env::remove_var("LARK_APP_SECRET");
            std::env::remove_var("FEISHU_TOKEN");
            std::env::remove_var(SHIM_ENV);
        }
    }

    #[cfg(unix)]
    #[test]
    fn shims_enforce_lark_wrangler_and_cf_policies() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let (agent, chief) = ensure_shims(tmp.path()).unwrap();
        let real_bin = tmp.path().join("real");
        fs::create_dir_all(&real_bin).unwrap();
        for name in [LARK_SHIM, CF_SHIM] {
            let p = real_bin.join(name);
            fs::write(&p, "#!/bin/sh\necho \"PASS:$*\"\n").unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let agent_path = format!("{}:{}:/usr/bin:/bin", agent.display(), real_bin.display());
        let chief_path = format!("{}:{}:/usr/bin:/bin", chief.display(), real_bin.display());
        let no_real = format!("{}:/usr/bin:/bin", agent.display());
        for dir in [&agent, &chief] {
            let p = format!("{}:/usr/bin:/bin", dir.display());
            let (code, out) = run_bin(&dir.join(WRANGLER_SHIM), &p, None, &["--version"]);
            assert_eq!(code, 126, "{out}");
            assert!(out.contains("permanently retired"), "{out}");
        }
        let cf_blocked: &[&[&str]] = &[
            &["-q", "accounts", "tokens", "create", "--name", "x"],
            &["user", "tokens", "delete", "tok1"],
            &["tokens", "roll", "tok1"],
            &["auth", "login"],
            &["auth", "export"],
        ];
        for args in cf_blocked {
            let (code, out) = run_bin(&agent.join(CF_SHIM), &agent_path, None, args);
            assert_eq!(code, 126, "cf {args:?}: {out}");
        }
        for args in [
            &["whoami"][..],
            &["auth", "status"][..],
            &["accounts", "list"][..],
        ] {
            let (code, out) = run_bin(&agent.join(CF_SHIM), &agent_path, None, args);
            assert_eq!(code, 0, "cf {args:?}: {out}");
            assert!(out.contains("PASS:"), "{out}");
        }
        let (code, out) = run_bin(
            &real_bin.join(CF_SHIM),
            &chief_path,
            None,
            &["tokens", "create"],
        );
        assert_eq!(code, 0, "{out}");
        let lark_blocked: &[&[&str]] = &[
            &["im", "+messages-send", "--chat-id", "oc_1"],
            &["im", "+messages-list", "--as", "user"],
            &["auth", "export"],
            &["docs", "create", "--title", "hello"],
            &["api", "-X", "POST", "/open-apis/im/v1/messages"],
        ];
        for args in lark_blocked {
            let (code, out) = run_bin(&agent.join(LARK_SHIM), &agent_path, None, args);
            assert_eq!(code, 126, "lark {args:?}: {out}");
        }
        let (code, out) = run_bin(
            &agent.join(LARK_SHIM),
            &agent_path,
            Some("block_all"),
            &["auth", "status"],
        );
        assert_eq!(code, 126, "{out}");
        let (code, out) = run_bin(
            &agent.join(LARK_SHIM),
            &agent_path,
            None,
            &["docs", "get", "--doc-id", "d1"],
        );
        assert_eq!(code, 0, "{out}");
        let (code, _) = run_bin(&agent.join(LARK_SHIM), &no_real, None, &["auth", "status"]);
        assert_eq!(code, 127);
    }
}
