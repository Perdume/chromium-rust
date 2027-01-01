// Blink UniversalGlobalScope::atob and btoa. Input is UTF-16, not UTF-8.
use super::*;
use base64::{
    Engine as _, alphabet,
    engine::{
        DecodePaddingMode,
        general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
    },
};
const FORGIVING: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

fn convert<const ENCODE: bool>(
    _: &JsValue,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let input = required(args, 0)?.to_string(cx)?;
    let mut bytes = Vec::with_capacity(input.len());
    for c in input.iter() {
        let Ok(b) = u8::try_from(c) else {
            let message = if ENCODE {
                "The string to be encoded contains characters outside of the Latin1 range."
            } else {
                "The string to be decoded contains characters outside of the Latin1 range."
            };
            return Err(exception::with_message(
                "InvalidCharacterError",
                Some(message),
                cx,
            )?);
        };
        if ENCODE || !matches!(b, 9 | 10 | 12 | 13 | 32) {
            bytes.push(b);
        }
    }
    if ENCODE {
        return Ok(JsString::from(STANDARD.encode(bytes)).into());
    }
    // Padding may be omitted, but partial or misplaced padding is invalid.
    if (bytes.len().is_multiple_of(4) || !bytes.contains(&b'='))
        && let Ok(out) = FORGIVING.decode(bytes)
    {
        return Ok(JsString::from(out.into_iter().map(char::from).collect::<String>()).into());
    }
    Err(exception::with_message(
        "InvalidCharacterError",
        Some("The string to be decoded is not correctly encoded."),
        cx,
    )?)
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_builtin_callable(
        js_string!("atob"),
        1,
        NativeFunction::from_fn_ptr(convert::<false>),
    )?;
    cx.register_global_builtin_callable(
        js_string!("btoa"),
        1,
        NativeFunction::from_fn_ptr(convert::<true>),
    )
}
