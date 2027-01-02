// CSSStyleSheet and CSSGroupingRule use the renderer's parser. No stylesheet
// loader runs while processing script requests, including @import rules.
use super::*;
use style::{
    shared_lock::{SharedRwLock, SharedRwLockReadGuard, ToCssWithGuard},
    stylesheets::{AllowImportRules, CssRule, CssRules, RulesMutateError, StylesheetContents},
};

fn encode(rule: &CssRule, guard: &SharedRwLockReadGuard, depth: usize) -> Option<Value> {
    use style_traits::ToCss;
    if depth > 32 {
        return None;
    }
    let mut entry = json!({"kind":rule.rule_type() as u8});
    let rules = match rule {
        CssRule::Style(style) => {
            let rule = style.read_with(guard);
            let mut css = CssStringWriter::new();
            rule.block.read_with(guard).to_css(&mut css).ok()?;
            entry["declarations"] = json!(css);
            entry["head"] = json!(cssparser::ToCss::to_css_string(&rule.selectors));
            rule.rules.as_ref().map(|r| r.read_with(guard))
        }
        CssRule::Media(media) => {
            entry["head"] = json!(format!(
                "@media {}",
                media.media_queries.read_with(guard).to_css_string()
            ));
            Some(media.rules.read_with(guard))
        }
        CssRule::Supports(rule) => {
            entry["head"] = json!(format!("@supports {}", rule.condition.to_css_string()));
            Some(rule.rules.read_with(guard))
        }
        _ => {
            let mut css = CssStringWriter::new();
            rule.to_css(guard, &mut css).ok()?;
            entry["text"] = json!(css);
            None
        }
    };
    if let Some(rules) = rules {
        entry["rules"] = encode_list(rules, guard, depth + 1)?;
    }
    Some(entry)
}
fn encode_list(list: &CssRules, guard: &SharedRwLockReadGuard, depth: usize) -> Option<Value> {
    list.0
        .iter()
        .map(|r| encode(r, guard, depth))
        .collect::<Option<Vec<_>>>()
        .map(Value::Array)
}
pub(super) fn parse(q: &Value, url: UrlExtraData, quirks: QuirksMode) -> Option<Value> {
    let lock = SharedRwLock::new();
    let contents = StylesheetContents::from_str(
        q["css"].as_str()?,
        url,
        Origin::Author,
        &lock,
        None,
        None,
        quirks,
        AllowImportRules::No,
        None,
    );
    let guard = lock.read();
    let rules = contents.rules.read_with(&guard);
    if q["op"] == "sheet" {
        return encode_list(rules, &guard, 0);
    }
    let parent = match q["parent"].as_u64() {
        Some(1) => Some(CssRuleType::Style),
        Some(4) => Some(CssRuleType::Media),
        Some(12) => Some(CssRuleType::Supports),
        _ => None,
    };
    match rules.parse_rule_for_insert(
        &lock,
        q["value"].as_str()?,
        &contents,
        usize::try_from(q["index"].as_u64()?).ok()?,
        parent.map(Into::into).unwrap_or_default(),
        parent.filter(|t| *t == CssRuleType::Style),
        None,
        AllowImportRules::No,
    ) {
        Ok(rule) => encode(&rule, &guard, 0),
        Err(e) => Some(json!(match e {
            RulesMutateError::Syntax => "SyntaxError",
            RulesMutateError::IndexSize => "IndexSizeError",
            RulesMutateError::HierarchyRequest => "HierarchyRequestError",
            RulesMutateError::InvalidState => "InvalidStateError",
        })),
    }
}
