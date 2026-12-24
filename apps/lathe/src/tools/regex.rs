#[derive(Clone, Debug)]
enum Atom {
    Any,
    Lit(char),
    Class {
        negated: bool,
        items: Vec<ClassItem>,
    },
}

#[derive(Clone, Debug)]
enum ClassItem {
    Single(char),
    Range(char, char),
    Digit,
    Word,
    Space,
}

#[derive(Clone, Debug)]
enum Quant {
    One,
    Opt,
    Star,
    Plus,
}

#[derive(Clone, Debug)]
struct Token {
    atom: Atom,
    quant: Quant,
}

#[derive(Clone, Debug)]
struct Branch {
    anchor_start: bool,
    anchor_end: bool,
    tokens: Vec<Token>,
}

pub struct Pattern {
    branches: Vec<Branch>,
    literal: Option<String>,
    ignore_case: bool,
}

impl Pattern {
    pub fn compile(raw: &str, is_regex: bool, ignore_case: bool) -> Result<Self, String> {
        if !is_regex {
            let needle = if ignore_case {
                raw.to_lowercase()
            } else {
                raw.to_string()
            };
            return Ok(Self {
                branches: Vec::new(),
                literal: Some(needle),
                ignore_case,
            });
        }
        let parts = split_alternation(raw);
        let mut branches = Vec::new();
        for part in parts {
            branches.push(parse_branch(part)?);
        }
        Ok(Self {
            branches,
            literal: None,
            ignore_case,
        })
    }

    pub fn is_match(&self, line: &str) -> bool {
        if let Some(needle) = &self.literal {
            if self.ignore_case {
                return line.to_lowercase().contains(needle);
            }
            return line.contains(needle);
        }
        let chars: Vec<char> = if self.ignore_case {
            line.to_lowercase().chars().collect()
        } else {
            line.chars().collect()
        };
        self.branches
            .iter()
            .any(|b| match_branch(b, &chars, self.ignore_case))
    }
}

fn split_alternation(raw: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut escaped = false;
    let mut in_class = false;
    for (idx, ch) in raw.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '[' && !in_class {
            in_class = true;
        } else if ch == ']' && in_class {
            in_class = false;
        } else if ch == '|' && !in_class {
            parts.push(&raw[start..idx]);
            start = idx + 1;
        }
    }
    parts.push(&raw[start..]);
    parts
}

fn parse_branch(raw: &str) -> Result<Branch, String> {
    let mut chars = raw.chars().peekable();
    let anchor_start = chars.peek() == Some(&'^');
    if anchor_start {
        chars.next();
    }
    let mut tokens = Vec::new();
    let mut anchor_end = false;
    while let Some(ch) = chars.next() {
        if ch == '$' && chars.peek().is_none() {
            anchor_end = true;
            break;
        }
        let atom = match ch {
            '.' => Atom::Any,
            '\\' => parse_escape(&mut chars)?,
            '[' => parse_class(&mut chars)?,
            other => Atom::Lit(other),
        };
        let quant = match chars.peek().copied() {
            Some('?') => {
                chars.next();
                Quant::Opt
            }
            Some('*') => {
                chars.next();
                Quant::Star
            }
            Some('+') => {
                chars.next();
                Quant::Plus
            }
            _ => Quant::One,
        };
        tokens.push(Token { atom, quant });
    }
    Ok(Branch {
        anchor_start,
        anchor_end,
        tokens,
    })
}

fn parse_escape(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<Atom, String> {
    let ch = chars.next().ok_or_else(|| "dangling escape".to_string())?;
    let atom = match ch {
        'd' => Atom::Class {
            negated: false,
            items: vec![ClassItem::Digit],
        },
        'w' => Atom::Class {
            negated: false,
            items: vec![ClassItem::Word],
        },
        's' => Atom::Class {
            negated: false,
            items: vec![ClassItem::Space],
        },
        'D' => Atom::Class {
            negated: true,
            items: vec![ClassItem::Digit],
        },
        'W' => Atom::Class {
            negated: true,
            items: vec![ClassItem::Word],
        },
        'S' => Atom::Class {
            negated: true,
            items: vec![ClassItem::Space],
        },
        't' => Atom::Lit('\t'),
        'n' => Atom::Lit('\n'),
        other => Atom::Lit(other),
    };
    Ok(atom)
}

fn parse_class(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<Atom, String> {
    let negated = chars.peek() == Some(&'^');
    if negated {
        chars.next();
    }
    let mut items = Vec::new();
    while let Some(ch) = chars.next() {
        if ch == ']' {
            return Ok(Atom::Class { negated, items });
        }
        let first = match parse_class_head(ch, chars, &mut items)? {
            Some(c) => c,
            None => continue,
        };
        if chars.peek() == Some(&'-') {
            chars.next();
            let end = chars
                .next()
                .ok_or_else(|| "unterminated range in class".to_string())?;
            items.push(ClassItem::Range(first, end));
        } else {
            items.push(ClassItem::Single(first));
        }
    }
    Err("unterminated character class".into())
}

fn parse_class_head(
    ch: char,
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    items: &mut Vec<ClassItem>,
) -> Result<Option<char>, String> {
    if ch != '\\' {
        return Ok(Some(ch));
    }
    match chars.next() {
        Some('d') => {
            items.push(ClassItem::Digit);
            Ok(None)
        }
        Some('w') => {
            items.push(ClassItem::Word);
            Ok(None)
        }
        Some('s') => {
            items.push(ClassItem::Space);
            Ok(None)
        }
        Some(esc) => Ok(Some(esc)),
        None => Err("unterminated character class".into()),
    }
}

fn match_branch(branch: &Branch, text: &[char], ignore_case: bool) -> bool {
    let max_start = if branch.anchor_start { 0 } else { text.len() };
    for start in 0..=max_start {
        if match_tokens(&branch.tokens, text, start, branch.anchor_end, ignore_case) {
            return true;
        }
    }
    false
}

fn match_tokens(
    tokens: &[Token],
    text: &[char],
    pos: usize,
    anchor_end: bool,
    ignore_case: bool,
) -> bool {
    let Some((first, rest)) = tokens.split_first() else {
        return !anchor_end || pos == text.len();
    };
    match first.quant {
        Quant::One => {
            pos < text.len()
                && atom_matches(&first.atom, text[pos], ignore_case)
                && match_tokens(rest, text, pos + 1, anchor_end, ignore_case)
        }
        Quant::Opt => {
            let take = pos < text.len()
                && atom_matches(&first.atom, text[pos], ignore_case)
                && match_tokens(rest, text, pos + 1, anchor_end, ignore_case);
            take || match_tokens(rest, text, pos, anchor_end, ignore_case)
        }
        Quant::Star => match_repeat(&first.atom, rest, text, pos, 0, anchor_end, ignore_case),
        Quant::Plus => match_repeat(&first.atom, rest, text, pos, 1, anchor_end, ignore_case),
    }
}

fn match_repeat(
    atom: &Atom,
    rest: &[Token],
    text: &[char],
    pos: usize,
    min: usize,
    anchor_end: bool,
    ignore_case: bool,
) -> bool {
    let mut end = pos;
    while end < text.len() && atom_matches(atom, text[end], ignore_case) {
        end += 1;
    }
    if end - pos < min {
        return false;
    }
    for next in (pos + min..=end).rev() {
        if match_tokens(rest, text, next, anchor_end, ignore_case) {
            return true;
        }
    }
    false
}

fn atom_matches(atom: &Atom, ch: char, ignore_case: bool) -> bool {
    match atom {
        Atom::Any => true,
        Atom::Lit(target) => {
            if ignore_case {
                target.to_lowercase().eq(ch.to_lowercase())
            } else {
                *target == ch
            }
        }
        Atom::Class { negated, items } => {
            let hit = items.iter().any(|item| class_hit(item, ch, ignore_case));
            if *negated { !hit } else { hit }
        }
    }
}

fn class_hit(item: &ClassItem, ch: char, ignore_case: bool) -> bool {
    match item {
        ClassItem::Digit => ch.is_ascii_digit(),
        ClassItem::Word => ch.is_ascii_alphanumeric() || ch == '_',
        ClassItem::Space => ch.is_whitespace(),
        ClassItem::Single(target) => {
            if ignore_case {
                target.to_lowercase().eq(ch.to_lowercase())
            } else {
                *target == ch
            }
        }
        ClassItem::Range(a, b) => {
            let (lo, hi) = (*a, *b);
            if ignore_case {
                let c = ch.to_ascii_lowercase();
                c >= lo.to_ascii_lowercase() && c <= hi.to_ascii_lowercase()
            } else {
                ch >= lo && ch <= hi
            }
        }
    }
}
