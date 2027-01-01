mod headers;
mod response;
use boa_engine::{JsObject, js_string};

use boa_engine::{Context, JsNativeError, JsResult, JsValue};

fn byte_string(value: &JsValue, cx: &mut Context) -> JsResult<String> {
    let text = value.to_string(cx)?;
    if text.iter().any(|unit| unit > 255) {
        return Err(JsNativeError::typ()
            .with_message("Expected a ByteString")
            .into());
    }
    Ok(text.to_std_string_lossy())
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    crate::pair_iterable::register::<headers::Headers>(cx)?;
    let json = cx
        .global_object()
        .get(js_string!("JSON"), cx)?
        .as_object()
        .unwrap();
    let parse = json.get(js_string!("parse"), cx)?.as_callable().unwrap();
    let stringify = json
        .get(js_string!("stringify"), cx)?
        .as_callable()
        .unwrap();
    cx.insert_data(JsonMethods { parse, stringify });
    cx.register_global_class::<response::Response>()
}

// Keep the realm's original JSON operations even if scripts replace globalThis.JSON.
struct JsonMethods {
    parse: JsObject,
    stringify: JsObject,
}
pub(crate) fn parse_json(text: JsValue, cx: &mut Context) -> JsResult<JsValue> {
    cx.get_data::<JsonMethods>()
        .unwrap()
        .parse
        .clone()
        .call(&JsValue::undefined(), &[text], cx)
}
