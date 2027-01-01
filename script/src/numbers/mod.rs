// Copyright 2011 the V8 project authors. See upstream/V8-LICENSE.
// Rust ports of v8/src/numbers/conversions{,-inl}.{cc,h} and the
// StringParseInt / StringParseFloat entry points in runtime-numbers.cc.
mod dtoa;
use boa_engine::{Context, JsArgs, JsResult, JsString, JsValue, NativeFunction, js_string};
pub(crate) use chromium_number::double_to_i32;
use chromium_number::{parse_float, parse_int};

fn integer(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    // ToString may throw or mutate the radix object; do it first.
    let text = args.get_or_undefined(0).to_string(cx)?;
    let radix = double_to_i32(args.get_or_undefined(1).to_number(cx)?);
    Ok(JsValue::from(parse_int(text.iter(), radix)))
}

fn float(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let text = args.get_or_undefined(0).to_string(cx)?;
    Ok(JsValue::from(parse_float(text.iter())))
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    dtoa::install(cx)?;
    let global = cx.global_object();
    let number = global.get(js_string!("Number"), cx)?.to_object(cx)?;
    for (name, len, func) in [
        ("parseInt", 2, NativeFunction::from_fn_ptr(integer)),
        ("parseFloat", 1, NativeFunction::from_fn_ptr(float)),
    ] {
        let key = JsString::from(name);
        cx.register_global_builtin_callable(key.clone(), len, func)?;
        let value = global.get(key.clone(), cx)?;
        number.set(key, value, true, cx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
