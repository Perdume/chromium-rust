// Web IDL sequence<sequence<USVString>>, record<USVString, USVString>
// and USVString overloads of the URLSearchParams constructor.
use super::{form::Pairs, *};

pub fn pairs(arg: &JsValue, cx: &mut Context) -> JsResult<Pairs> {
    if arg.is_undefined() {
        return Ok(vec![]);
    }
    if !arg.is_object() {
        let text = arg.to_string(cx)?.to_std_string_lossy();
        return Ok(form::parse(text.strip_prefix('?').unwrap_or(&text)));
    }
    crate::sequence::string_pairs(arg, cx, |value, cx| {
        Ok(value.to_string(cx)?.to_std_string_lossy())
    })
}
