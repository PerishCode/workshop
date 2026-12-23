use super::*;

#[derive(Args, Clone, Default, Debug, PartialEq, Eq)]
pub struct PageArgs {
    #[arg(long)]
    pub limit: Option<usize>,
    #[arg(long)]
    pub before: Option<String>,
    #[arg(long)]
    pub after: Option<String>,
    #[arg(long, alias = "query")]
    pub q: Option<String>,
    #[arg(long)]
    pub full: bool,
}

fn encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

impl PageArgs {
    pub fn is_empty(&self) -> bool {
        self.limit.is_none()
            && self.before.is_none()
            && self.after.is_none()
            && self.q.as_deref().is_none_or(|s| s.trim().is_empty())
            && !self.full
    }

    pub fn append_to(&self, params: &mut Vec<String>) {
        if let Some(limit) = self.limit {
            params.push(format!("limit={limit}"));
        }
        if let Some(before) = self.before.as_deref() {
            params.push(format!("before={}", encode_query(before)));
        }
        if let Some(after) = self.after.as_deref() {
            params.push(format!("after={}", encode_query(after)));
        }
        if let Some(q) = self.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("q={}", encode_query(q)));
        }
        if self.full {
            params.push("full=true".into());
        }
    }

    pub fn append_text(&self, params: &mut Vec<String>) {
        if let Some(limit) = self.limit {
            params.push(format!("limit={limit}"));
        }
        if let Some(q) = self.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            params.push(format!("q={}", encode_query(q)));
        }
        if self.full {
            params.push("full=true".into());
        }
    }

    pub fn path(&self, base: &str, mut params: Vec<String>) -> String {
        self.append_to(&mut params);
        if params.is_empty() {
            base.to_string()
        } else {
            format!("{base}?{}", params.join("&"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_args_parse_and_encode() {
        let parsed = Cli::try_parse_from([
            "workshop",
            "group",
            "list",
            "--limit",
            "15",
            "--before",
            "01930000-0000-7000-8000-000000000001",
            "--q",
            "alpha beta&co",
            "--full",
        ])
        .unwrap();
        let Action::Group(Group::List { page, .. }) = parsed.cmd else {
            panic!()
        };
        assert_eq!(page.limit, Some(15));
        assert_eq!(
            page.before.as_deref(),
            Some("01930000-0000-7000-8000-000000000001")
        );
        assert_eq!(page.after, None);
        assert_eq!(page.q.as_deref(), Some("alpha beta&co"));
        assert!(page.full);
        assert_eq!(
            page.path("groups", vec!["status=active".into()]),
            "groups?status=active&limit=15&before=01930000-0000-7000-8000-000000000001&q=alpha%20beta%26co&full=true"
        );
    }

    #[test]
    fn page_args_defaults_stay_empty_and_parse_all_commands() {
        let empty = PageArgs::default();
        assert!(empty.is_empty());
        assert_eq!(empty.path("channels", Vec::new()), "channels");
        let g = "00000000-0000-0000-0000-000000000001";
        let cases: Vec<Vec<&str>> = vec![
            vec!["workshop", "group", "list", "--after", "c1", "--limit", "5"],
            vec![
                "workshop", "agent", "list", "--group", g, "--q", "lead", "--full",
            ],
            vec![
                "workshop", "task", "list", "--group", g, "--before", "t1", "--limit", "10",
            ],
            vec![
                "workshop", "material", "list", "--group", g, "--after", "m1", "--full",
            ],
            vec![
                "workshop", "item", "list", "--group", g, "--q", "p-1", "--limit", "7",
            ],
            vec![
                "workshop", "board", "read", "--group", g, "--before", "12", "--q", "hi", "--full",
            ],
            vec![
                "workshop", "channel", "list", "--limit", "3", "--q", "chat", "--full",
            ],
        ];
        for argv in cases {
            assert!(Cli::try_parse_from(&argv).is_ok(), "failed: {argv:?}");
        }
        let parsed = Cli::try_parse_from([
            "workshop",
            "agent",
            "list",
            "--group",
            g,
            "--include-retired",
            "--status",
            "all",
            "--query",
            "alpha",
            "--limit",
            "50",
        ])
        .unwrap();
        assert!(matches!(parsed.cmd, Action::Agent(Agent::List { .. })));
    }
}
