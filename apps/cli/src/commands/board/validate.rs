use super::super::*;

pub(super) fn create(title: &str, facts: &[String], schema: &Value) -> Result {
    let title_count = title.trim().chars().count();
    if title.trim().is_empty() || title.contains(['\n', '\r']) || title_count > 80 {
        return Err(format!(
            "title has {title_count} chars and exceeds the 80-char budget or is empty/multiline"
        )
        .into());
    }
    if facts.len() > 3 {
        return Err(format!(
            "facts has {} items and exceeds the 3-item budget",
            facts.len()
        )
        .into());
    }
    let mut total = 0;
    for (index, fact) in facts.iter().enumerate() {
        let count = fact.chars().count();
        if fact.contains(['\n', '\r']) || count > 140 {
            return Err(format!(
                "fact {} has {count} chars and exceeds the 140-char budget or is multiline",
                index + 1
            )
            .into());
        }
        total += count;
    }
    if total > 320 {
        return Err(format!("facts combined length {total} chars exceeds 320-char budget; condense into <=3 single-line bullets or attach full context via --material <UUID> / use --discuss").into());
    }
    if let Err(error) = workshop_core::validate_budget(title, facts, schema) {
        return Err(error.into());
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Value {
        serde_json::json!({"properties":{"decision":{"enum":["yes", "no"]}}})
    }

    #[test]
    fn rejects_title_and_fact_budgets() {
        assert!(create(&"界".repeat(81), &[], &schema()).is_err());
        assert!(
            create(
                "ok",
                &["a".into(), "b".into(), "c".into(), "d".into()],
                &schema()
            )
            .is_err()
        );
        assert!(create("ok", &["界".repeat(141)], &schema()).is_err());
        assert!(create("ok", &["界".repeat(160), "界".repeat(161)], &schema()).is_err());
        assert!(create("ok\nno", &[], &schema()).is_err());
    }

    #[test]
    fn accepts_valid_unicode_input() {
        assert!(create("标题", &["事实".into()], &schema()).is_ok());
    }
}
