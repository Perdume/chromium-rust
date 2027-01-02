// CSSStyleSheet and CSSGroupingRule use the renderer's parser. No stylesheet
// loader runs while processing script requests, including @import rules.
use super::*;
use style::{
    shared_lock::{SharedRwLock, SharedRwLockReadGuard, ToCssWithGuard},
    stylesheets::keyframes_rule::{Keyframe, KeyframeSelectors},
    stylesheets::{AllowImportRules, CssRule, CssRules, RulesMutateError, StylesheetContents},
};

fn frame(rule: &Keyframe, guard: &SharedRwLockReadGuard) -> Option<Value> {
    use style_traits::ToCss;
    let mut css = CssStringWriter::new();
    rule.block.read_with(guard).to_css(&mut css).ok()?;
    Some(json!({"kind":8, "head":rule.selector.to_css_string(), "declarations":css}))
}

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
        CssRule::Keyframes(lock) => {
            let group = lock.read_with(guard);
            entry["head"] = json!(group.name.as_atom().to_string());
            entry["prefixed"] = json!(group.vendor_prefix.is_some());
            entry["rules"] = Value::Array(
                group
                    .keyframes
                    .iter()
                    .map(|f| frame(f.read_with(guard), guard))
                    .collect::<Option<Vec<_>>>()?,
            );
            None
        }
        CssRule::Namespace(ns) => {
            let mut css = CssStringWriter::new();
            rule.to_css(guard, &mut css).ok()?;
            entry["text"] = json!(css);
            entry["prefix"] = json!(
                ns.prefix
                    .as_ref()
                    .map(|p| p.0.to_string())
                    .unwrap_or_default()
            );
            entry["uri"] = json!(ns.url.to_string());
            None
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
    if q["op"] == "keyText" {
        use style_traits::ToCss;
        let mut p = cssparser::Parser::new(q["value"].as_str()?);
        return Some(Value::String(
            p.parse_entirely(KeyframeSelectors::parse)
                .ok()?
                .to_css_string(),
        ));
    }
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
    if q["op"] == "keyframe" {
        let parsed = Keyframe::parse(q["value"].as_str()?, &contents, &lock).ok()?;
        let guard = lock.read();
        return frame(parsed.read_with(&guard), &guard);
    }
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
