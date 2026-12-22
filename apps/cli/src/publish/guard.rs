use super::Result;
use std::{fs, path::Path};

fn identifier(value: u8) -> bool {
    value.is_ascii_alphanumeric() || value == b'_'
}
fn bounded(line: &[u8], start: usize, prefix: &[u8], length: usize) -> bool {
    let end = start + prefix.len() + length;
    (start == 0 || !identifier(line[start - 1]))
        && end <= line.len()
        && (end == line.len() || !identifier(line[end]))
}
fn fixed_chars(line: &[u8], prefix: &[u8], length: usize, allowed: fn(u8) -> bool) -> bool {
    (0..line.len()).any(|i| {
        line[i..].starts_with(prefix)
            && i + prefix.len() + length <= line.len()
            && line[i + prefix.len()..i + prefix.len() + length]
                .iter()
                .all(|value| allowed(*value))
            && bounded(line, i, prefix, length)
    })
}
fn token(line: &[u8], prefix: &[u8], minimum: usize, allowed: fn(u8) -> bool) -> bool {
    (0..line.len()).any(|i| {
        if !line[i..].starts_with(prefix) {
            return false;
        }
        let mut end = i + prefix.len();
        while end < line.len() && allowed(line[end]) {
            end += 1;
        }
        end - i - prefix.len() >= minimum
    })
}
fn scan_line(line: &str, terms: &[String]) -> Vec<String> {
    let bytes = line.as_bytes();
    let mut rules = Vec::new();
    for prefix in [b"cli_".as_slice(), b"oc_", b"ou_", b"on_", b"om_"] {
        let size = if prefix.len() == 4 { 16 } else { 32 };
        if fixed_chars(bytes, prefix, size, |value| {
            value.is_ascii_digit() || (b'a'..=b'f').contains(&value)
        }) {
            rules.push("platform id".into());
        }
    }
    let webhook = ["open.feishu.cn", "/open-apis/bot/v2/hook/"].concat();
    if line.contains(&webhook) {
        rules.push("webhook".into());
    }
    for prefix in [b"ghp_".as_slice(), b"gho_", b"ghu_", b"ghs_", b"ghr_"] {
        if token(bytes, prefix, 36, |v| v.is_ascii_alphanumeric()) {
            rules.push("access token".into());
        }
    }
    if token(bytes, b"github_pat_", 50, identifier) {
        rules.push("access token".into());
    }
    if token(bytes, b"sk-", 24, |v| {
        v.is_ascii_alphanumeric() || v == b'_' || v == b'-'
    }) {
        rules.push("secret key".into());
    }
    if fixed_chars(bytes, b"AKIA", 16, |value| {
        value.is_ascii_uppercase() || value.is_ascii_digit()
    }) || line.contains(&["-----", "BEGIN "].concat())
        && line.contains(&["PRIVATE ", "KEY-----"].concat())
    {
        rules.push("private key".into());
    }
    for prefix in [b"xoxb-".as_slice(), b"xoxp-", b"xoxr-", b"xoxs-"] {
        if token(bytes, prefix, 20, |v| !v.is_ascii_whitespace()) {
            rules.push("access token".into());
        }
    }
    for scheme in ["https://", "http://"] {
        if let Some(start) = line.find(scheme) {
            let value = &line[start..];
            let value = value
                .split(|c: char| c.is_whitespace() || c == '"' || c == '\'')
                .next()
                .unwrap_or(value);
            if value.split("//").nth(1).is_some_and(|v| {
                v.contains('@') && v.split('@').next().is_some_and(|v| v.contains(':'))
            }) {
                rules.push("url credentials".into());
            }
        }
    }
    let lower = line.to_ascii_lowercase();
    for term in terms {
        if !term.is_empty() && lower.contains(&term.to_ascii_lowercase()) {
            rules.push(format!("deny term {term}"));
        }
    }
    rules
}
pub fn verify(root: &Path, terms: &[String]) -> Result<Vec<String>> {
    let mut hits = Vec::new();
    fn append(hits: &mut Vec<String>, relative: &str, line: usize, value: &str, terms: &[String]) {
        for rule in scan_line(value, terms) {
            hits.push(format!("{relative}:{line}: [{rule}] {value}"));
        }
    }
    fn walk(path: &Path, root: &Path, terms: &[String], hits: &mut Vec<String>) -> Result<()> {
        for item in fs::read_dir(path)? {
            let item = item?;
            let p = item.path();
            if p.file_name().is_some_and(|v| v == ".git") {
                continue;
            }
            if p.is_dir() {
                walk(&p, root, terms, hits)?;
                continue;
            }
            let name = p.file_name().and_then(|v| v.to_str()).unwrap_or_default();
            if [".pem", ".key", ".p12", ".pfx", ".db", ".sqlite", ".env"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
                && name != ".env.example"
            {
                let relative = p.strip_prefix(root).unwrap_or(&p).display();
                hits.push(format!("{relative}:1: [sensitive file]"));
                continue;
            }
            let data = fs::read(&p)?;
            let text = String::from_utf8_lossy(&data);
            let relative = p.strip_prefix(root).unwrap_or(&p).display().to_string();
            for (line, value) in text.lines().enumerate() {
                append(hits, &relative, line + 1, value, terms);
            }
        }
        Ok(())
    }
    walk(root, root, terms, &mut hits)?;
    if hits.is_empty() {
        Ok(hits)
    } else {
        Err(hits.join("\n").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn valid_names_do_not_match() {
        assert!(scan_line("cli_command_tree_is_valid ou_operator", &[]).is_empty());
    }
    #[test]
    fn detects_ids_and_terms() {
        assert_eq!(
            scan_line(
                &[["cli_", "0123456789abcdef"].concat(), " secretcorp".into()].concat(),
                &["secretcorp".into()]
            )
            .len(),
            2
        );
    }
    #[test]
    fn detects_secret_patterns() {
        let line = [
            ["ou_", &"a".repeat(32)].concat(),
            ["ghp_", &"a".repeat(36)].concat(),
            ["github_pat_", &"a".repeat(50)].concat(),
            ["sk-", &"a".repeat(24)].concat(),
            ["AKIA", &"A".repeat(16)].concat(),
            ["xoxb-", &"a".repeat(20)].concat(),
            [
                ["https://user", ":pass@example.test"].concat(),
                "-----BEGIN ".to_string(),
                ["PRIVATE ", "KEY-----"].concat(),
            ]
            .concat(),
        ]
        .join(" ");
        assert!(scan_line(&line, &[]).len() >= 7);
        assert!(scan_line("ou_operator cli_command_tree_is_valid", &[]).is_empty());
    }
    #[test]
    fn handles_sensitive_files_and_env_example() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("secret.pem"), "x").unwrap();
        fs::write(root.path().join(".env.example"), "safe").unwrap();
        assert!(verify(root.path(), &[]).is_err());
        fs::remove_file(root.path().join("secret.pem")).unwrap();
        assert!(verify(root.path(), &[]).is_ok());
    }
    #[test]
    fn deny_terms_are_case_insensitive() {
        assert!(
            scan_line("AcMe.Ops", &["acme.ops".into()])
                .iter()
                .any(|v| v.contains("deny term"))
        );
    }
}
