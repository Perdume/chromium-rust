// Web IDL sequence<sequence<USVString>>, record<USVString, USVString>
// and USVString overloads of the URLSearchParams constructor.
use super::{form::Pairs, *};
use boa_engine::{JsSymbol, builtins::object::OrdinaryObject};
use std::collections::HashMap;

use crate::sequence::{iter_error, sequence};

pub fn pairs(arg: &JsValue, cx: &mut Context) -> JsResult<Pairs> {
    if arg.is_undefined() {
        return Ok(vec![]);
    }
    let Some(obj) = arg.as_object() else {
        let text = arg.to_string(cx)?.to_std_string_lossy();
        return Ok(form::parse(text.strip_prefix('?').unwrap_or(&text)));
    };
    let method = obj.get(JsSymbol::iterator(), cx)?;
    if !method.is_undefined() && !method.is_null() {
        let pairs = sequence(arg, &method, cx, |pair, cx| {
            let iter = pair
                .as_object()
                .ok_or_else(iter_error)?
                .get(JsSymbol::iterator(), cx)?;
            sequence(pair, &iter, cx, |s, cx| {
                Ok(s.to_string(cx)?.to_std_string_lossy())
            })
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
    let mut pairs = Pairs::new();
    let mut positions = HashMap::<String, usize>::new();
    for key in obj.own_property_keys(cx)? {
        let prop = JsValue::from(key.clone());
        if !OrdinaryObject::property_is_enumerable(arg, std::slice::from_ref(&prop), cx)?
            .to_boolean()
        {
            continue;
        }
        let name = prop.to_string(cx)?.to_std_string_lossy();
        let value = obj.get(key, cx)?.to_string(cx)?.to_std_string_lossy();
        if let Some(i) = positions.get(&name) {
            pairs[*i].1 = value;
        } else {
            positions.insert(name.clone(), pairs.len());
            pairs.push((name, value));
        }
    }
    Ok(pairs)
}
