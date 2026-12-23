use serde::{Deserialize, Deserializer, Serialize, de};
use uuid::Uuid;

pub const DEFAULT_PAGE_LIMIT: usize = 20;
pub const MAX_PAGE_LIMIT: usize = 100;

fn opt_usize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Num(usize),
        Text(String),
    }
    let Some(raw) = Option::<Raw>::deserialize(d)? else {
        return Ok(None);
    };
    let Raw::Text(s) = raw else {
        let Raw::Num(v) = raw else { unreachable!() };
        return Ok(Some(v));
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<usize>()
        .map(Some)
        .map_err(de::Error::custom)
}

fn opt_bool<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        Flag(bool),
        Text(String),
    }
    let Some(raw) = Option::<Raw>::deserialize(d)? else {
        return Ok(None);
    };
    let Raw::Text(s) = raw else {
        let Raw::Flag(v) = raw else { unreachable!() };
        return Ok(Some(v));
    };
    match s.trim().to_ascii_lowercase().as_str() {
        "" => Ok(None),
        "true" | "1" => Ok(Some(true)),
        "false" | "0" => Ok(Some(false)),
        other => Err(de::Error::custom(format!("invalid boolean: {other}"))),
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct PageQuery {
    #[serde(default, deserialize_with = "opt_usize")]
    pub limit: Option<usize>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default, deserialize_with = "opt_bool")]
    pub full: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageMeta {
    pub next_cursor: Option<String>,
    pub prev_cursor: Option<String>,
    pub has_more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    InvalidCursor(String),
    ConflictCursors,
}

impl std::fmt::Display for PageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidCursor(raw) => write!(f, "invalid cursor: {raw}"),
            Self::ConflictCursors => f.write_str("cannot combine before and after cursors"),
        }
    }
}

impl std::error::Error for PageError {}

pub fn parse_cursor(raw: &str) -> Result<Uuid, PageError> {
    let trimmed = raw.trim();
    Uuid::parse_str(trimmed).map_err(|_| PageError::InvalidCursor(trimmed.to_string()))
}

fn parse_opt(raw: Option<&str>) -> Result<Option<Uuid>, PageError> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(value) => parse_cursor(value).map(Some),
        None => Ok(None),
    }
}

impl PageQuery {
    pub fn effective_limit(&self) -> usize {
        self.limit
            .unwrap_or(DEFAULT_PAGE_LIMIT)
            .clamp(1, MAX_PAGE_LIMIT)
    }

    pub fn is_full(&self) -> bool {
        self.full.unwrap_or(false)
    }

    pub fn needle(&self) -> Option<String> {
        self.q
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
    }

    pub fn parsed_cursors(&self) -> Result<(Option<Uuid>, Option<Uuid>), PageError> {
        let before = parse_opt(self.before.as_deref())?;
        let after = parse_opt(self.after.as_deref())?;
        if before.is_some() && after.is_some() {
            return Err(PageError::ConflictCursors);
        }
        Ok((before, after))
    }
}

pub fn matches_needle(needle: Option<&str>, fields: &[&str]) -> bool {
    let Some(needle) = needle else {
        return true;
    };
    fields.iter().any(|f| f.to_lowercase().contains(needle))
}

fn build_meta<T>(
    items: &[T],
    has_more: bool,
    total: usize,
    id_of: &impl Fn(&T) -> Uuid,
) -> PageMeta {
    let prev_cursor = items.first().map(|item| id_of(item).to_string());
    let next_cursor = items.last().map(|item| id_of(item).to_string());
    PageMeta {
        next_cursor,
        prev_cursor,
        has_more,
        total: Some(total),
    }
}

pub fn paginate_by_id<T>(
    items: Vec<T>,
    query: &PageQuery,
    id_of: impl Fn(&T) -> Uuid,
    matches: impl Fn(&T, &str) -> bool,
) -> Result<(Vec<T>, PageMeta), PageError> {
    paginate_by_id_limit(items, query, query.effective_limit(), id_of, matches)
}

pub fn paginate_by_id_limit<T>(
    items: Vec<T>,
    query: &PageQuery,
    limit: usize,
    id_of: impl Fn(&T) -> Uuid,
    matches: impl Fn(&T, &str) -> bool,
) -> Result<(Vec<T>, PageMeta), PageError> {
    let (before, after) = query.parsed_cursors()?;
    let needle = query.needle();
    let mut filtered: Vec<T> = match needle.as_deref() {
        Some(n) => items.into_iter().filter(|item| matches(item, n)).collect(),
        None => items,
    };
    let total = filtered.len();
    filtered.sort_by_key(|item| std::cmp::Reverse(id_of(item)));
    if let Some(cursor) = after {
        let mut window: Vec<T> = filtered
            .into_iter()
            .filter(|item| id_of(item) > cursor)
            .collect();
        window.reverse();
        let has_more = window.len() > limit;
        if has_more {
            window.truncate(limit);
        }
        window.reverse();
        let meta = build_meta(&window, has_more, total, &id_of);
        return Ok((window, meta));
    }
    let mut window: Vec<T> = match before {
        Some(cursor) => filtered
            .into_iter()
            .filter(|item| id_of(item) < cursor)
            .collect(),
        None => filtered,
    };
    let has_more = window.len() > limit;
    if has_more {
        window.truncate(limit);
    }
    let meta = build_meta(&window, has_more, total, &id_of);
    Ok((window, meta))
}

pub fn paginate_by_id_asc<T>(
    items: Vec<T>,
    query: &PageQuery,
    id_of: impl Fn(&T) -> Uuid,
    matches: impl Fn(&T, &str) -> bool,
) -> Result<(Vec<T>, PageMeta), PageError> {
    let (before, after) = query.parsed_cursors()?;
    let limit = query.effective_limit();
    let needle = query.needle();
    let mut filtered: Vec<T> = match needle.as_deref() {
        Some(n) => items.into_iter().filter(|item| matches(item, n)).collect(),
        None => items,
    };
    let total = filtered.len();
    filtered.sort_by_key(&id_of);
    if let Some(cursor) = before {
        let mut window: Vec<T> = filtered
            .into_iter()
            .filter(|item| id_of(item) < cursor)
            .collect();
        window.reverse();
        let has_more = window.len() > limit;
        if has_more {
            window.truncate(limit);
        }
        window.reverse();
        let meta = build_meta(&window, has_more, total, &id_of);
        return Ok((window, meta));
    }
    let mut window: Vec<T> = match after {
        Some(cursor) => filtered
            .into_iter()
            .filter(|item| id_of(item) > cursor)
            .collect(),
        None => filtered,
    };
    let has_more = window.len() > limit;
    if has_more {
        window.truncate(limit);
    }
    let meta = build_meta(&window, has_more, total, &id_of);
    Ok((window, meta))
}

pub fn apply_page<T>(
    items: Vec<T>,
    query: &PageQuery,
    id_of: impl Fn(&T) -> Uuid,
    matches: impl Fn(&T, &str) -> bool,
) -> Result<(Vec<T>, PageMeta), PageError> {
    let (before, after) = query.parsed_cursors()?;
    if before.is_some() || after.is_some() {
        return paginate_by_id(items, query, id_of, matches);
    }
    let limit = query.effective_limit();
    let needle = query.needle();
    let mut filtered: Vec<T> = match needle.as_deref() {
        Some(n) => items.into_iter().filter(|item| matches(item, n)).collect(),
        None => items,
    };
    let total = filtered.len();
    let has_more = filtered.len() > limit;
    if has_more {
        filtered.truncate(limit);
    }
    let meta = build_meta(&filtered, has_more, total, &id_of);
    Ok((filtered, meta))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(count: usize) -> Vec<(Uuid, String)> {
        (0..count)
            .map(|i| {
                let id = Uuid::from_u128(1000 + i as u128);
                (id, format!("Item-{i}"))
            })
            .collect()
    }

    #[test]
    fn limit_defaults_and_clamps() {
        assert_eq!(PageQuery::default().effective_limit(), 20);
        let zero = PageQuery {
            limit: Some(0),
            ..Default::default()
        };
        assert_eq!(zero.effective_limit(), 1);
        let huge = PageQuery {
            limit: Some(500),
            ..Default::default()
        };
        assert_eq!(huge.effective_limit(), 100);
    }

    #[test]
    fn rejects_invalid_and_conflicting_cursors() {
        let bad = PageQuery {
            before: Some("not-a-uuid".into()),
            ..Default::default()
        };
        assert!(matches!(
            paginate_by_id(ids(3), &bad, |x| x.0, |_, _| true),
            Err(PageError::InvalidCursor(_))
        ));
        let both = PageQuery {
            before: Some(Uuid::from_u128(1001).to_string()),
            after: Some(Uuid::from_u128(1000).to_string()),
            ..Default::default()
        };
        assert_eq!(
            paginate_by_id(ids(3), &both, |x| x.0, |_, _| true),
            Err(PageError::ConflictCursors)
        );
    }

    #[test]
    fn bidirectional_desc_walk_and_query_filter() {
        let data = ids(5);
        let p1q = PageQuery {
            limit: Some(2),
            ..Default::default()
        };
        let (p1, m1) = paginate_by_id(data.clone(), &p1q, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            p1.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-4", "Item-3"]
        );
        assert!(m1.has_more);
        assert_eq!(m1.total, Some(5));

        let p2q = PageQuery {
            limit: Some(2),
            before: m1.next_cursor.clone(),
            ..Default::default()
        };
        let (p2, m2) = paginate_by_id(data.clone(), &p2q, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            p2.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-2", "Item-1"]
        );
        assert!(m2.has_more);

        let p3q = PageQuery {
            limit: Some(2),
            before: m2.next_cursor.clone(),
            ..Default::default()
        };
        let (p3, m3) = paginate_by_id(data.clone(), &p3q, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            p3.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-0"]
        );
        assert!(!m3.has_more);

        let back = PageQuery {
            limit: Some(2),
            after: m3.prev_cursor.clone(),
            ..Default::default()
        };
        let (b1, bm1) = paginate_by_id(data.clone(), &back, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            b1.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-2", "Item-1"]
        );
        assert!(bm1.has_more);

        let filtered = PageQuery {
            q: Some("item-3".into()),
            ..Default::default()
        };
        let (hits, hm) = paginate_by_id(
            data,
            &filtered,
            |x| x.0,
            |x, n| matches_needle(Some(n), &[&x.1]),
        )
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].1, "Item-3");
        assert!(!hm.has_more);
        assert_eq!(hm.total, Some(1));
    }

    #[test]
    fn asc_and_native_order_helpers() {
        let data = ids(4);
        let q = PageQuery {
            limit: Some(2),
            ..Default::default()
        };
        let (p1, m1) = paginate_by_id_asc(data.clone(), &q, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            p1.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-0", "Item-1"]
        );
        assert!(m1.has_more);
        let q2 = PageQuery {
            limit: Some(2),
            after: m1.next_cursor,
            ..Default::default()
        };
        let (p2, m2) = paginate_by_id_asc(data.clone(), &q2, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            p2.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-2", "Item-3"]
        );
        assert!(!m2.has_more);

        let mut custom = data;
        custom.swap(0, 3);
        let (native, nm) = apply_page(custom, &q, |x| x.0, |_, _| true).unwrap();
        assert_eq!(
            native.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            vec!["Item-3", "Item-1"]
        );
        assert!(nm.has_more);
    }
}
