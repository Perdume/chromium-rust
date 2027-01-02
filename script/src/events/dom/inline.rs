// A limited inline declaration view. Parsed properties live on a per-element
// prototype so only JS overrides are sent as individual style edits. The host
// parses the full style attribute, including priorities and custom properties.
use super::*;
use cssparser::{Delimiter, Parser};

pub(super) fn style(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) != 1 {
        return Err(invalid("Expected Element"));
    }
    if let Some(style) = get(o, |n| n.inline_style.clone()) {
        return Ok(style.into());
    }
    let style = JsObject::with_object_proto(cx.intrinsics());
    update(o, |n| n.inline_style = Some(style.clone()));
    refresh(o, cx)?;
    Ok(style.into())
}

pub(super) fn refresh(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    let Some(style) = get(o, |n| n.inline_style.clone()) else {
        return Ok(());
    };
    // Avoid invoking page-defined getters while updating an attribute.
    for key in style.own_property_keys(cx)? {
        let configurable = style
            .borrow()
            .properties()
            .get(&key)
            .and_then(|d| d.configurable())
            == Some(true);
        if configurable {
            style.delete_property_or_throw(key, cx)?;
        }
    }
    let base = JsObject::with_object_proto(cx.intrinsics());
    if let Some(value) = attr(o, "style") {
        let css = value.to_std_string_lossy();
        let mut parser = Parser::new(&css);
        while !parser.is_exhausted() {
            let declaration = parser.parse_until_after::<_, _, ()>(Delimiter::Semicolon, |p| {
                let name = p.expect_ident_cloned()?.to_ascii_lowercase();
                p.expect_colon()?;
                let start = p.position();
                while p.next().is_ok() {}
                Ok((name, p.slice_from(start).trim()))
            });
            if let Ok((name, value)) = declaration
                && !name.starts_with("--")
                && !value.is_empty()
            {
                let mut property = String::new();
                let mut upper = false;
                for c in name.chars() {
                    if c == '-' {
                        upper = true;
                        continue;
                    }
                    property.push(if upper { c.to_ascii_uppercase() } else { c });
                    upper = false;
                }
                base.create_data_property_or_throw(
                    JsString::from(property),
                    JsString::from(value),
                    cx,
                )?;
            }
        }
    }
    style.set_prototype(Some(base));
    Ok(())
}
