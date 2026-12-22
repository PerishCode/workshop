use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Instant,
};
pub fn matches(patterns: &[String], text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    patterns.iter().any(|pattern| {
        let needle = if pattern == "default" {
            "502|503|crashloop|oomkilled|blocked|outage|service down"
        } else {
            pattern.as_str()
        };
        needle
            .split('|')
            .any(|part| !part.trim().is_empty() && lower.contains(&part.to_ascii_lowercase()))
    })
}
pub fn allowed(channel: &str, chat: &str, patterns: &[String], text: &str, cooldown: u64) -> bool {
    if !matches(patterns, text) {
        return false;
    }
    static SEEN: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    let seen = SEEN.get_or_init(|| Mutex::new(HashMap::new()));
    let key = format!("{channel}:{chat}");
    let mut state = seen.lock().unwrap();
    if state
        .get(&key)
        .is_some_and(|at| at.elapsed().as_secs() < cooldown)
    {
        return false;
    }
    state.insert(key, Instant::now());
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_parts_do_not_match() {
        assert!(!matches(&["|".into()], "ordinary"));
    }
    #[test]
    fn cooldown_is_per_chat() {
        let p = vec!["default".into()];
        assert!(allowed("c", "a", &p, "outage", 60));
        assert!(!allowed("c", "a", &p, "outage", 60));
        assert!(allowed("c", "b", &p, "outage", 60));
    }
}
