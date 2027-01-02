mod rules;
// CSSStyleDeclaration and CSSComputedStyleDeclaration. Keep the parser,
// registered properties and document URL in the renderer. A worker can
// submit declarations or ask for a value using a previously validated slot.
use super::*;
use style::{
    context::QuirksMode,
    properties::{
        NonCustomPropertyId, PropertyId, SourcePropertyDeclaration,
        declaration_block::{Importance, SourcePropertyDeclarationUpdate, parse_style_attribute},
        parse_one_declaration_into,
    },
    stylesheets::{CssRuleType, Origin, UrlExtraData},
};
use style_traits::{CssStringWriter, ParsingMode};

pub(super) fn names() -> Value {
    json!(
        NonCustomPropertyId::iter()
            .map(|id| id.name())
            .filter(|name| blitz_dom::css_property_is_supported(name))
            .collect::<Vec<_>>()
    )
}

fn computed(page: &Page, ids: &[NodeId], q: &Value) -> Option<Value> {
    let doc = &page.doc;
    let mut id = *ids.get(usize::try_from(q["slot"].as_u64()?).ok()?)?;
    let node = doc.get_node(id)?;
    id = match q["pseudo"].as_str()? {
        "" => id,
        "before" => node.before()?,
        "after" => node.after()?,
        _ => return None,
    };
    let n = doc.get_node(id)?;
    let mut top = n;
    while let Some(parent) = top.parent_node() {
        top = parent;
    }
    if top.id != doc.root_node().id {
        return None;
    }
    let key = q["property"].as_str()?;
    if key.is_empty() {
        let mut names = blitz_dom::resolved_style_property_names().to_vec();
        names.sort_by_key(|name| name.starts_with('-'));
        let mut names = json!(names);
        if let Some(styles) = n.primary_styles() {
            let props = styles.custom_properties();
            let mut vars = vec![];
            for i in 0..props.inherited.len() + props.non_inherited.len() {
                if let Some((name, Some(_))) = props.property_at(i) {
                    vars.push(format!("--{name}"));
                }
            }
            vars.sort();
            names
                .as_array_mut()?
                .extend(vars.into_iter().map(Value::String));
        }
        if q["typed"] == true {
            // Typed OM uses computed values before layout resolves auto
            // and percentages. Snapshot all longhands in one host turn.
            let stored = n.primary_styles();
            let undisplayed;
            let styles: &style::properties::ComputedValues = match &stored {
                Some(s) => s,
                None => {
                    undisplayed = doc.resolve_undisplayed_style(id)?;
                    &undisplayed
                }
            };
            let mut result = serde_json::Map::new();
            let mut remaining = 8_000_000usize;
            for name in names.as_array()?.iter().filter_map(Value::as_str) {
                let property = PropertyId::parse_enabled_for_all_content(name).ok()?;
                let text = match property.as_shorthand() {
                    Err(key) => styles.computed_value_to_string(key),
                    Ok(_) => doc.resolved_style_value(id, name),
                };
                remaining = remaining.checked_sub(text.len() + name.len())?;
                result.insert(name.to_owned(), Value::String(text));
            }
            return Some(Value::Object(result));
        }
        return Some(names);
    }
    let property = if key.starts_with("--") {
        key.to_owned()
    } else {
        key.to_ascii_lowercase()
    };
    Some(Value::String(doc.resolved_style_value(id, &property)))
}

fn query(page: &Page, ids: &[NodeId], q: &Value) -> Option<Value> {
    let op = q["op"].as_str()?;
    if op == "computed" {
        return computed(page, ids, q);
    }
    if op == "typedProperty" {
        let name = q["property"].as_str()?;
        let id = PropertyId::parse_enabled_for_all_content(name).ok()?;
        return Some(json!(id.is_shorthand()));
    }
    if op == "frameProperty" {
        let name = q["property"].as_str()?;
        let id = PropertyId::parse_enabled_for_all_content(name).ok()?;
        return Some(json!(id.is_animatable()));
    }
    let css = q["css"].as_str()?;
    let url = UrlExtraData::from(page.doc.base_url().clone());
    let quirks = if page.queue.quirks {
        QuirksMode::Quirks
    } else {
        QuirksMode::NoQuirks
    };
    if op == "frameOffset" {
        use style::parser::{Parse, ParserContext};
        use style::values::specified::Number;
        let context = ParserContext::new(
            Origin::Author,
            &url,
            Some(CssRuleType::Keyframe),
            ParsingMode::DEFAULT,
            quirks,
            Default::default(),
            None,
            None,
            Default::default(),
        );
        let mut parser = cssparser::Parser::new(q["value"].as_str()?);
        let number = parser.parse_entirely(|p| Number::parse(&context, p)).ok()?;
        return Some(json!(number.resolve()?));
    }
    if matches!(op, "sheet" | "insert" | "keyframe" | "keyText") {
        return rules::parse(q, url, quirks);
    }
    let kind = if q["keyframe"] == true {
        CssRuleType::Keyframe
    } else {
        CssRuleType::Style
    };
    let mut block = parse_style_attribute(css, &url, None, quirks, kind);
    let serialize = |b: &style::properties::PropertyDeclarationBlock| {
        let mut text = CssStringWriter::new();
        b.to_css(&mut text).ok()?;
        Some(Value::String(text))
    };
    match op {
        "text" => return serialize(&block),
        "list" => {
            return Some(json!(
                block
                    .declarations()
                    .iter()
                    .map(|decl| decl.id().name())
                    .collect::<Vec<_>>()
            ));
        }
        _ => {}
    }
    let property = PropertyId::parse_enabled_for_all_content(q["property"].as_str()?).ok()?;
    match op {
        "unparsed" => Some(json!(block.has_unparsed_value(&property))),
        "priority" => Some(json!(if block.property_priority(&property).important() {
            "important"
        } else {
            ""
        })),
        "get" | "remove" => {
            let mut value = CssStringWriter::new();
            block.property_value_to_css(&property, &mut value).ok()?;
            if op == "get" {
                return Some(Value::String(value));
            }
            let first = block.first_declaration_to_remove(&property)?;
            block.remove_property(&property, first);
            Some(json!([serialize(&block)?, value]))
        }
        "set" | "frameValue" => {
            let value = q["value"].as_str()?;
            let priority = if q["important"].as_bool()? {
                Importance::Important
            } else {
                Importance::Normal
            };
            let mut decls = SourcePropertyDeclaration::default();
            parse_one_declaration_into(
                &mut decls,
                property.clone(),
                value,
                Origin::Author,
                &url,
                None,
                ParsingMode::DEFAULT,
                quirks,
                kind,
            )
            .ok()?;
            // CSSOM replacement can lower priority. Appending a second
            // declaration to a parsed block would preserve an old !important.
            let mut update = SourcePropertyDeclarationUpdate::default();
            if !block.prepare_for_update(&decls, priority, &mut update) {
                return None;
            }
            block.update(decls.drain(), priority, &mut update);
            if op == "frameValue" {
                let mut text = CssStringWriter::new();
                block.property_value_to_css(&property, &mut text).ok()?;
                return Some(json!([serialize(&block)?, text]));
            }
            serialize(&block)
        }
        _ => None,
    }
}

pub(super) fn reply(page: &Page, ids: &[NodeId], q: &Value) -> Value {
    if ["css", "value", "property", "pseudo"]
        .iter()
        .any(|k| q[*k].as_str().is_some_and(|s| s.len() > 1_000_000))
    {
        return Value::Null;
    }
    query(page, ids, q).unwrap_or_default()
}
