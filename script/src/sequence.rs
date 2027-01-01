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
