use serde_json::Value;

pub(crate) const CMD_KEYS: &[&str] = &["command", "CommandLine", "cmd"];

fn value_text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string).or_else(|| {
        value.as_array().and_then(|values| {
            values
                .iter()
                .map(Value::as_str)
                .collect::<Option<Vec<_>>>()
                .map(|parts| parts.join(" "))
        })
    })
}

pub(crate) fn find_value(item: &Value, keys: &[&str]) -> Option<String> {
    let srcs = [
        item,
        &item["arguments"],
        &item["args"],
        &item["rawInput"],
        &item["input"],
    ];
    for src in srcs.into_iter().filter(|v| v.is_object()) {
        for key in keys {
            if let Some(result) = value_text(&src[*key]).filter(|s| !s.trim().is_empty()) {
                return Some(result);
            }
        }
    }
    None
}

fn is_env(token: &str) -> bool {
    let Some((key, _)) = token.split_once('=') else {
        return false;
    };
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn take_token(input: &str) -> Option<(&str, &str)> {
    let input = input.trim_start();
    let quote = input.chars().next().filter(|c| matches!(c, '\'' | '"'));
    let start = usize::from(quote.is_some());
    let end = if let Some(quote) = quote {
        input[start..].find(quote).map(|i| start + i)
    } else {
        input.find(char::is_whitespace).or(Some(input.len()))
    }?;
    Some((
        &input[start..end],
        &input[end + usize::from(quote.is_some())..],
    ))
}

fn strip_leading(input: &str) -> &str {
    let mut input = input.trim();
    loop {
        let Some((token, rest)) = take_token(input) else {
            return input;
        };
        if is_env(token) {
            input = rest.trim_start();
            continue;
        }
        if token != "cd" {
            return input;
        }
        let Some((_, rest)) = take_token(rest) else {
            return input;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix("&&").or_else(|| rest.strip_prefix(';')) else {
            return input;
        };
        input = rest.trim_start();
    }
}

fn unwrap_shell(cmd: &str) -> String {
    let cmd = cmd.trim();
    let Some((shell, rest)) = take_token(cmd) else {
        return cmd.into();
    };
    let shell = shell.rsplit('/').next().unwrap_or_default();
    if !matches!(shell, "zsh" | "bash" | "sh") {
        return strip_leading(cmd).into();
    }
    let Some((flag, inner)) = take_token(rest) else {
        return strip_leading(cmd).into();
    };
    if !matches!(flag, "-c" | "-lc" | "-cl") {
        return strip_leading(cmd).into();
    }
    let inner = inner.trim();
    let inner = if inner.len() >= 2
        && matches!(
            (inner.as_bytes()[0], inner.as_bytes()[inner.len() - 1]),
            (b'"', b'"') | (b'\'', b'\'')
        ) {
        &inner[1..inner.len() - 1]
    } else {
        inner
    };
    strip_leading(inner).into()
}

pub(crate) fn shell_prefix(name: &str, cmd: &str) -> Option<String> {
    let cmd = unwrap_shell(cmd);
    let mut tokens = cmd.split_whitespace();
    let bin = tokens.next()?.rsplit('/').next().unwrap_or_default();
    if bin.is_empty() {
        return None;
    }
    let bad = |t: &&str| {
        t.starts_with('-')
            || matches!(*t, "|" | "&&" | "||" | ";" | ">" | ">>" | "<")
            || t.contains(['/', '\'', '"'])
    };
    match tokens.next().filter(|t| !bad(t)) {
        Some(s) => Some(format!("{name}:{bin} {s}")),
        None => Some(format!("{name}:{bin}")),
    }
}
