// DocumentOrShadowRoot.adoptedStyleSheets. Preserve the observable array
// object across assignments. Never call page code from a renderer snapshot.
use super::*;
use boa_engine::{
    JsSymbol,
    object::builtins::{JsArray, JsProxy},
    property::PropertyKey,
};
use serde_json::Value;

const LIMIT: u64 = 4096;
fn checked(v: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    let o = v
        .as_object()
        .filter(rules::is_sheet)
        .ok_or_else(|| invalid("Expected CSSStyleSheet"))?;
    if !rules::constructed(&o) {
        return Err(event::exception("NotAllowedError", cx)?);
    }
    Ok(o)
}
fn backing(o: &JsObject, cx: &mut Context) -> JsResult<(JsObject, JsObject)> {
    if kind(o) != 9 && shadow::host(o).is_none() {
        return Err(invalid("Expected Document or ShadowRoot"));
    }
    if let Some(pair) = get(o, |n| n.adopted.clone()) {
        return Ok(pair);
    }
    let array: JsObject = JsArray::new(cx)?.into();
    let proxy: JsObject = JsProxy::builder(array.clone())
        .set(|_, args, cx| {
            let target = args[0].as_object().unwrap();
            let key = args[1].to_property_key(cx)?;
            let value = &args[2];
            let len = JsArray::from_object(target.clone())?.length(cx)?;
            let ok = match key {
                PropertyKey::Index(i) => {
                    let idx = u64::from(i.get());
                    if idx > len || idx >= LIMIT {
                        return Ok(false.into());
                    }
                    let sheet = checked(value, cx)?;
                    target.create_data_property(key, sheet, cx)?
                }
                PropertyKey::String(ref k) if k == "length" => {
                    let n = value.to_number(cx)?;
                    if n > len as f64 {
                        return Ok(false.into());
                    }
                    target.set(key, n, false, cx)?
                }
                _ => target.create_data_property(key, value.clone(), cx)?,
            };
            cssom::invalidate(cx);
            Ok(ok.into())
        })
        .delete_property(|_, args, cx| {
            let target = args[0].as_object().unwrap();
            let key = args[1].to_property_key(cx)?;
            if let PropertyKey::Index(i) = key {
                let len = JsArray::from_object(target.clone())?.length(cx)?;
                if u64::from(i.get()) + 1 != len {
                    return Ok(false.into());
                }
                cssom::invalidate(cx);
                return Ok(target.set(js_string!("length"), len - 1, false, cx)?.into());
            }
            if matches!(&key,PropertyKey::String(k) if k=="length") {
                return Ok(false.into());
            }
            Ok(target.delete_property_or_throw(key, cx)?.into())
        })
        .define_property(|_, _, _| Ok(false.into()))
        .prevent_extensions(|_, _, _| Ok(false.into()))
        .build(cx)?
        .into();
    update(o, |n| n.adopted = Some((array.clone(), proxy.clone())));
    Ok((array, proxy))
}
pub(in crate::events::dom) fn get_list(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    Ok(backing(o, cx)?.1.into())
}
pub(in crate::events::dom) fn assign(
    o: &JsObject,
    v: &JsValue,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let src = v.as_object().ok_or_else(|| invalid("Expected sequence"))?;
    let iter = src
        .get(JsSymbol::iterator(), cx)?
        .as_callable()
        .ok_or_else(|| invalid("Not iterable"))?
        .call(v, &[], cx)?;
    let next = iter
        .as_object()
        .ok_or_else(|| invalid("Invalid iterator"))?
        .get(js_string!("next"), cx)?
        .as_callable()
        .ok_or_else(|| invalid("Missing next"))?;
    let mut items = Vec::new();
    loop {
        let step = next
            .call(&iter, &[], cx)?
            .as_object()
            .ok_or_else(|| invalid("Invalid iterator result"))?;
        if step.get(js_string!("done"), cx)?.to_boolean() {
            break;
        }
        if items.len() >= LIMIT as usize {
            return Err(invalid("Too many sheets"));
        }
        items.push(checked(&step.get(js_string!("value"), cx)?, cx)?);
    }
    let (array, _) = backing(o, cx)?;
    array.set(js_string!("length"), 0, true, cx)?;
    for (i, item) in items.into_iter().enumerate() {
        array.create_data_property_or_throw(i, item, cx)?;
    }
    cssom::invalidate(cx);
    Ok(JsValue::undefined())
}
pub(in crate::events::dom) fn snapshot(o: &JsObject) -> Option<Value> {
    let (array, _) = get(o, |n| n.adopted.clone())?;
    let mut entries: Vec<_> = array
        .borrow()
        .properties()
        .index_properties()
        .filter_map(|(i, d)| Some((i, d.value()?.as_object()?)))
        .collect();
    entries.sort_unstable_by_key(|v| v.0);
    Some(Value::Array(
        entries
            .iter()
            .filter_map(|(_, sheet)| rules::adopted(sheet))
            .collect(),
    ))
}
