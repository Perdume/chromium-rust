mod headers;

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
    crate::pair_iterable::register::<headers::Headers>(cx)
}
