use super::DeliveryAction;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct CageConfig {
    pub chat_per_minute: usize,
    pub proactive_secs: u64,
    pub global_minute: usize,
    pub global_hour: usize,
    pub duplicate_secs: u64,
    pub extra_terms: Vec<String>,
    pub secret_prefixes: Vec<String>,
}
impl Default for CageConfig {
    fn default() -> Self {
        Self {
            chat_per_minute: 12,
            proactive_secs: 5,
            global_minute: 60,
            global_hour: 600,
            duplicate_secs: 30,
            extra_terms: Vec::new(),
            secret_prefixes: Vec::new(),
        }
    }
}
impl CageConfig {
    pub fn environment() -> Self {
        let mut c = Self::default();
        c.chat_per_minute = env_usize("WORKSHOP_IRONCAGE_CHAT_PER_MIN", c.chat_per_minute);
        c.proactive_secs = env_usize(
            "WORKSHOP_IRONCAGE_PROACTIVE_CD_SECS",
            c.proactive_secs as usize,
        ) as u64;
        c.extra_terms = terms("WORKSHOP_IRONCAGE_EXTRA_TERMS");
        c.secret_prefixes = terms("WORKSHOP_IRONCAGE_SECRET_PREFIXES");
        if let Ok(path) = std::env::var("WORKSHOP_IRONCAGE_CONFIG") {
            if let Ok(value) = fs::read_to_string(path) {
                c.extra_terms.extend(file_terms(&value));
            }
        }
        c
    }
}
fn env_usize(name: &str, fallback: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(fallback)
}
fn terms(name: &str) -> Vec<String> {
    std::env::var(name)
        .unwrap_or_default()
        .split(',')
        .filter(|v| !v.is_empty())
        .map(String::from)
        .collect()
}
fn file_terms(value: &str) -> Vec<String> {
    value
        .lines()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(String::from)
        .collect()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CageLayer {
    RateLimit,
    TextLimit,
    SensitivePath,
    CredentialLeak,
}
#[derive(Clone, Debug)]
pub struct CageViolation {
    pub layer: CageLayer,
    pub code: &'static str,
    pub reason: &'static str,
    pub force_leader_fallback: bool,
}
struct State {
    chats: HashMap<String, VecDeque<Instant>>,
    minute: VecDeque<Instant>,
    hour: VecDeque<Instant>,
    recent: HashMap<String, Instant>,
    sends: HashMap<String, Instant>,
}
pub struct Ironcage {
    config: CageConfig,
    state: Mutex<State>,
}
impl Ironcage {
    pub fn new(config: CageConfig) -> Self {
        Self {
            config,
            state: Mutex::new(State {
                chats: HashMap::new(),
                minute: VecDeque::new(),
                hour: VecDeque::new(),
                recent: HashMap::new(),
                sends: HashMap::new(),
            }),
        }
    }
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<Ironcage> = OnceLock::new();
        GLOBAL.get_or_init(|| Self::new(CageConfig::environment()))
    }
    pub fn check(&self, action: &DeliveryAction) -> Result<(), CageViolation> {
        let (text, chat, reaction) = match action {
            DeliveryAction::SendMessage {
                receive_id,
                content,
                ..
            } => (content.as_str(), receive_id.as_str(), false),
            DeliveryAction::ReplyMessage {
                message_id,
                content,
                ..
            } => (content.as_str(), message_id.as_str(), false),
            DeliveryAction::EditMessage {
                message_id,
                content,
                ..
            } => (content.as_str(), message_id.as_str(), false),
            DeliveryAction::PatchCard {
                message_id, card, ..
            } => {
                let text = serde_json::to_string(card).unwrap_or_default();
                return self.check_text_rate(&text, message_id, false);
            }
            DeliveryAction::AddReaction { .. }
            | DeliveryAction::DeleteReaction { .. }
            | DeliveryAction::UploadMedia { .. } => ("", "", true),
        };
        if reaction {
            return Ok(());
        }
        self.check_text_rate(
            text,
            chat,
            matches!(action, DeliveryAction::SendMessage { .. }),
        )
    }
    pub fn check_content(&self, action: &DeliveryAction) -> Result<(), CageViolation> {
        let text = match action {
            DeliveryAction::SendMessage { content, .. }
            | DeliveryAction::ReplyMessage { content, .. }
            | DeliveryAction::EditMessage { content, .. } => content.as_str(),
            DeliveryAction::PatchCard { card, .. } => {
                &serde_json::to_string(card).unwrap_or_default()
            }
            _ => return Ok(()),
        };
        self.text(text)?;
        self.sensitive(text)?;
        self.credential(text)
    }
    fn check_text_rate(
        &self,
        text: &str,
        chat: &str,
        proactive: bool,
    ) -> Result<(), CageViolation> {
        self.text(text)?;
        self.sensitive(text)?;
        self.credential(text)?;
        self.rate(chat, text, proactive)
    }
    fn text(&self, text: &str) -> Result<(), CageViolation> {
        let t = text.trim();
        if t.is_empty() || t.chars().count() > 20_000 || t.len() > 65_536 {
            return Err(v(CageLayer::TextLimit, "text_limit", false));
        }
        let l = t.to_ascii_lowercase();
        if t.contains("@所有人") || l.contains("<at user_id=\"all\">") || mention_all(&l) {
            return Err(v(CageLayer::TextLimit, "mention_all", false));
        }
        Ok(())
    }
    fn sensitive(&self, text: &str) -> Result<(), CageViolation> {
        let terms = [
            "/Users/",
            "/home/",
            ".local/state/workshop",
            "workshop.perish",
            "x-workshop-lease",
            "workshop-lease",
            "WORKSHOP_LEASE_TOKEN",
            "/.workshop/",
            ".ssh/id_",
            ".aws/credentials",
            "/etc/shadow",
        ];
        if terms.iter().any(|v| text.contains(v))
            || self
                .config
                .extra_terms
                .iter()
                .any(|v| !v.is_empty() && text.contains(v))
        {
            return Err(v(CageLayer::SensitivePath, "sensitive_path", false));
        }
        Ok(())
    }
    fn credential(&self, text: &str) -> Result<(), CageViolation> {
        for prefix in [
            "sk-", "ghp_", "gho_", "ghu_", "ghs_", "xoxb-", "xoxp-", "xoxa-",
        ]
        .into_iter()
        .chain(self.config.secret_prefixes.iter().map(String::as_str))
        {
            let min = if prefix == "sk-" || prefix.starts_with('x') {
                16
            } else {
                20
            };
            if token_after(text, prefix, min) {
                return Err(v(CageLayer::CredentialLeak, "credential_leak", true));
            }
        }
        for prefix in ["AKIA", "ASIA"] {
            if token_upper(text, prefix) {
                return Err(v(CageLayer::CredentialLeak, "credential_leak", true));
            }
        }
        if bearer(text) || jwt(text) || uri_secret(text) || text.contains("PRIVATE KEY-----") {
            return Err(v(CageLayer::CredentialLeak, "credential_leak", true));
        }
        Ok(())
    }
    fn rate(&self, chat: &str, text: &str, proactive: bool) -> Result<(), CageViolation> {
        let now = Instant::now();
        let mut s = self.state.lock().unwrap();
        trim(&mut s.minute, now, 60);
        trim(&mut s.hour, now, 3600);
        let chat_len = {
            let q = s.chats.entry(chat.into()).or_default();
            trim(q, now, 60);
            q.len()
        };
        if s.minute.len() >= self.config.global_minute
            || s.hour.len() >= self.config.global_hour
            || chat_len >= self.config.chat_per_minute
        {
            return Err(v(CageLayer::RateLimit, "rate_limit", false));
        }
        if proactive
            && s.sends
                .get(chat)
                .is_some_and(|at| at.elapsed() < Duration::from_secs(self.config.proactive_secs))
        {
            return Err(v(CageLayer::RateLimit, "proactive_cooldown", false));
        }
        let hash = hex::encode(Sha256::digest(text.as_bytes()));
        if s.recent
            .get(&hash)
            .is_some_and(|at| at.elapsed() < Duration::from_secs(self.config.duplicate_secs))
        {
            return Err(v(CageLayer::RateLimit, "duplicate_flood", false));
        }
        s.minute.push_back(now);
        s.hour.push_back(now);
        s.chats.entry(chat.into()).or_default().push_back(now);
        s.recent.insert(hash, now);
        if proactive {
            s.sends.insert(chat.into(), now);
        }
        Ok(())
    }
}
fn v(layer: CageLayer, code: &'static str, force: bool) -> CageViolation {
    CageViolation {
        layer,
        code,
        reason: "outbound content blocked",
        force_leader_fallback: force,
    }
}
fn trim(q: &mut VecDeque<Instant>, now: Instant, secs: u64) {
    while q
        .front()
        .is_some_and(|at| now.duration_since(*at) >= Duration::from_secs(secs))
    {
        q.pop_front();
    }
}
fn token_after(text: &str, prefix: &str, min: usize) -> bool {
    text.match_indices(prefix).any(|(i, _)| {
        (i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric())
            && text[i + prefix.len()..]
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
                .count()
                >= min
    })
}
fn mention_all(text: &str) -> bool {
    text.len() >= 4
        && (0..=text.len() - 4).any(|i| {
            &text.as_bytes()[i..i + 4] == b"@all"
                && (i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric())
                && (i + 4 == text.len() || !text.as_bytes()[i + 4].is_ascii_alphanumeric())
        })
}
fn token_upper(text: &str, prefix: &str) -> bool {
    text.match_indices(prefix).any(|(i, _)| {
        (i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric())
            && text[i + 4..].bytes().take(16).count() == 16
            && text[i + 4..]
                .bytes()
                .take(16)
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    })
}
fn bearer(text: &str) -> bool {
    text.split("Bearer ")
        .skip(1)
        .any(|v| v.split_whitespace().next().is_some_and(|v| v.len() >= 20))
}
fn jwt(text: &str) -> bool {
    let p: Vec<_> = text.split('.').collect();
    p.len() == 3 && p.iter().all(|v| v.starts_with("eyJ") && v.len() >= 11)
}
fn uri_secret(text: &str) -> bool {
    text.split("://").skip(1).any(|v| {
        v.split('@').next().is_some_and(|auth| {
            auth.contains(':') && auth.split(':').nth(1).is_some_and(|p| p.len() >= 4)
        })
    })
}
pub fn check(action: &DeliveryAction) -> Result<(), String> {
    Ironcage::global()
        .check(action)
        .map_err(|v| v.code.to_string())
}
pub fn check_content(action: &DeliveryAction) -> Result<(), String> {
    Ironcage::global()
        .check_content(action)
        .map_err(|v| v.code.to_string())
}
