mod headers;
mod policy;
mod request;
pub(crate) use request::loader::{
    active, cancel_image, forget, needs_dispatch, outgoing, receive, request_font, request_image,
};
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
    cx.register_global_class::<response::Response>()?;
    cx.register_global_class::<request::Request>()?;
    request::loader::install(cx)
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

// Web IDL Body mixin. Only snapshot references before a read, since
// acquiring the reader can synchronously invoke an author pull callback.
use crate::blob::streams::body;
use boa_engine::{
    JsString, NativeFunction,
    class::{Class, ClassBuilder},
    object::builtins::JsPromise,
};

trait Body: Class {
    fn parts(&self) -> (JsValue, JsObject);
    fn snapshot(this: &JsValue) -> JsResult<(JsValue, JsObject)> {
        let obj = this
            .as_object()
            .ok_or_else(|| JsNativeError::typ().with_message("Invalid Body receiver"))?;
        Ok(obj
            .downcast_ref::<Self>()
            .ok_or_else(|| JsNativeError::typ().with_message("Invalid Body receiver"))?
            .parts())
    }
    fn install_body(class: &mut ClassBuilder<'_>) {
        for method in ["arrayBuffer", "blob", "bytes", "text", "json", "formData"] {
            class.method(
                JsString::from(method),
                0,
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let result = Self::snapshot(this).and_then(|(stream, headers)| {
                        let mime = headers
                            .downcast_ref::<headers::Headers>()
                            .unwrap()
                            .content_type();
                        body::consume(&stream, method, mime, cx)
                    });
                    match result {
                        Ok(v) => Ok(v),
                        Err(e) => Ok(JsPromise::reject(e, cx)?.into()),
                    }
                }),
            );
        }
        class.method(
            js_string!("textStream"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| {
                let (stream, _) = Self::snapshot(this)?;
                body::text_stream(&stream, cx)
            }),
        );
    }
}

fn resolve_url(input: &str, cx: &Context) -> JsResult<url::Url> {
    let base = url::Url::parse(&crate::modules::base(cx))
        .or_else(|_| url::Url::parse(&crate::modules::document_url(cx)))
        .ok();
    Ok(url::Url::options()
        .base_url(base.as_ref())
        .parse(input)
        .map_err(|_| JsNativeError::typ().with_message("Invalid URL"))?)
}
