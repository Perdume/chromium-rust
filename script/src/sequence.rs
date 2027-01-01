// Shared Web IDL sequence conversion. The caller looks up @@iterator
// exactly once, including when choosing between sequence and record.
use boa_engine::{Context, JsNativeError, JsResult, JsValue, js_string};

pub fn iter_error() -> JsNativeError {
    JsNativeError::typ().with_message("Expected an iterable object")
}

pub fn sequence<T>(
    value: &JsValue,
    method: &JsValue,
    cx: &mut Context,
    convert: impl Fn(&JsValue, &mut Context) -> JsResult<T>,
) -> JsResult<Vec<T>> {
    let iterator = method
        .as_callable()
        .ok_or_else(iter_error)?
        .call(value, &[], cx)?;
    let obj = iterator.as_object().ok_or_else(iter_error)?;
    let next = obj
        .get(js_string!("next"), cx)?
        .as_callable()
        .ok_or_else(iter_error)?;
    let mut result = vec![];
    loop {
        let step = next
            .call(&iterator, &[], cx)?
            .as_object()
            .ok_or_else(iter_error)?;
        if step.get(js_string!("done"), cx)?.to_boolean() {
            return Ok(result);
        }
        let item = step.get(js_string!("value"), cx)?;
        match convert(&item, cx) {
            Ok(item) => result.push(item),
            Err(e) => {
                // IteratorClose preserves the original conversion error.
                if let Ok(close) = obj.get(js_string!("return"), cx)
                    && let Some(f) = close.as_callable()
                {
                    let _ = f.call(&iterator, &[], cx);
                }
                return Err(e);
            }
        }
    }
}

// Web IDL sequence<sequence<T>> or record<T,T>. Convert the entire
// initializer before applying interface-specific validation.
pub fn string_pairs(
    arg: &JsValue,
    cx: &mut Context,
    convert: fn(&JsValue, &mut Context) -> JsResult<String>,
) -> JsResult<Vec<(String, String)>> {
    use boa_engine::{JsSymbol, builtins::object::OrdinaryObject};
    use std::collections::HashMap;
    let obj = arg.as_object().ok_or_else(iter_error)?;
    let method = obj.get(JsSymbol::iterator(), cx)?;
    if !method.is_undefined() && !method.is_null() {
        let pairs = sequence(arg, &method, cx, |pair, cx| {
            let iter = pair
                .as_object()
                .ok_or_else(iter_error)?
                .get(JsSymbol::iterator(), cx)?;
            sequence(pair, &iter, cx, convert)
        })?;
        return pairs
            .into_iter()
            .map(|pair| {
                let [key, value]: [String; 2] = pair.try_into().map_err(|_| {
                    JsNativeError::typ()
                        .with_message("Sequence initializer must only contain pair elements")
                })?;
                Ok((key, value))
            })
            .collect();
    }
    // Conversion of unpaired UTF-16 surrogates to U+FFFD can make two
    // originally different property names denote the same record field.
    let mut pairs = Vec::<(String, String)>::new();
    let mut positions = HashMap::<String, usize>::new();
    for key in obj.own_property_keys(cx)? {
        let prop = JsValue::from(key.clone());
        if !OrdinaryObject::property_is_enumerable(arg, std::slice::from_ref(&prop), cx)?
            .to_boolean()
        {
            continue;
        }
        let name = convert(&prop, cx)?;
        let value = convert(&obj.get(key, cx)?, cx)?;
        if let Some(i) = positions.get(&name) {
            pairs[*i].1 = value;
        } else {
            positions.insert(name.clone(), pairs.len());
            pairs.push((name, value));
        }
    }
    Ok(pairs)
}
