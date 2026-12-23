use std::collections::HashSet;

const EXEMPT_PREFIXES: &[&str] = &["img_v3_", "file_v3_", "om_", "oc_", "ou_", "cli_", "ste_"];

pub fn has_credential(text: &str, extra_prefixes: &[String]) -> bool {
    credential_rule(text, extra_prefixes).is_some()
}

pub(crate) fn credential_rule(text: &str, extra_prefixes: &[String]) -> Option<&'static str> {
    for prefix in [
        "sk-", "ghp_", "gho_", "ghu_", "ghs_", "xoxb-", "xoxp-", "xoxa-",
    ]
    .into_iter()
    .chain(extra_prefixes.iter().map(String::as_str))
    {
        let min = if prefix == "sk-" || prefix.starts_with('x') {
            16
        } else {
            20
        };
        if token_after(text, prefix, min) {
            return Some("secret_prefix");
        }
    }
    for prefix in ["AKIA", "ASIA"] {
        if token_upper(text, prefix) {
            return Some("aws_access_key");
        }
    }
    if bearer(text) {
        return Some("bearer_token");
    }
    if jwt(text) {
        return Some("jwt_token");
    }
    if uri_secret(text) {
        return Some("uri_userinfo");
    }
    if text.contains("PRIVATE KEY-----") {
        return Some("private_key_pem");
    }
    None
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn enclosing_token(text: &str, pos: usize) -> &str {
    let bytes = text.as_bytes();
    let mut start = pos;
    while start > 0 && is_token_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = pos;
    while end < bytes.len() && is_token_byte(bytes[end]) {
        end += 1;
    }
    &text[start..end]
}

fn is_exempt_id(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| "\"'`()[]{}<>,;.".contains(c));
    EXEMPT_PREFIXES
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
        || is_uuid(trimmed)
}

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8usize, 4, 4, 4, 12])
            .all(|(part, len)| part.len() == len && part.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn token_after(text: &str, prefix: &str, min: usize) -> bool {
    text.match_indices(prefix).any(|(i, _)| {
        (i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric())
            && !is_exempt_id(enclosing_token(text, i))
            && text[i + prefix.len()..]
                .bytes()
                .take_while(|b| is_token_byte(*b))
                .count()
                >= min
    })
}

fn token_upper(text: &str, prefix: &str) -> bool {
    text.match_indices(prefix).any(|(i, _)| {
        (i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric())
            && !is_exempt_id(enclosing_token(text, i))
            && text[i + prefix.len()..].bytes().take(16).count() == 16
            && text[i + prefix.len()..]
                .bytes()
                .take(16)
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    })
}

fn bearer(text: &str) -> bool {
    let mut tokens = text.split_whitespace();
    while let Some(token) = tokens.next() {
        if token.eq_ignore_ascii_case("bearer")
            && tokens.next().map(bearer_candidate).unwrap_or(false)
        {
            return true;
        }
    }
    false
}

fn bearer_candidate(value: &str) -> bool {
    let value = value.trim_matches(|c: char| "\"'`()[]{}<>,;".contains(c));
    bearer_token(value)
}

fn jwt(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "\"'`()[]{}<>,;:=/".contains(c))
        .any(|token| {
            let token = token.trim_end_matches(['.', '!', '?']);
            let p: Vec<_> = token.split('.').collect();
            p.len() == 3
                && p[0].starts_with("eyJ")
                && p[1].starts_with("eyJ")
                && p[0].len() >= 10
                && p[1].len() >= 10
                && p[2].len() >= 10
                && p.iter().all(|part| valid_jwt_segment(part))
        })
}

fn valid_jwt_segment(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn uri_secret(text: &str) -> bool {
    text.split("://").skip(1).any(|v| {
        let authority = v
            .split(|c: char| {
                c == '/' || c == '?' || c == '#' || c.is_whitespace() || "\"'`()[]<>,;".contains(c)
            })
            .next()
            .unwrap_or_default();
        let Some((userinfo, host)) = authority.rsplit_once('@') else {
            return false;
        };
        let Some((user, pass)) = userinfo.split_once(':') else {
            return false;
        };
        !host.is_empty()
            && !user.is_empty()
            && pass.len() >= 4
            && !user.chars().any(char::is_whitespace)
            && !pass.chars().any(char::is_whitespace)
            && !placeholder(pass)
    })
}

fn placeholder(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "<password>",
        "<pass>",
        "<token>",
        "xxxx",
        "****",
        "...",
        "your_password",
        "your_",
        "changeme",
        "placeholder",
        "$pass",
    ]
    .iter()
    .any(|item| lower == *item || lower.contains(item))
        || lower.starts_with('$')
        || (lower.starts_with('<') && lower.ends_with('>'))
        || (lower.starts_with("${") && lower.ends_with('}'))
}

fn bearer_token(token: &str) -> bool {
    let token = token.trim_end_matches(['.', '!', '?']);
    token.len() >= 24
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
        && !placeholder(token)
        && !is_exempt_id(token)
        && !token.contains("://")
        && token.split('-').count() != 5
        && token
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<HashSet<_>>()
            .len()
            >= 8
}
