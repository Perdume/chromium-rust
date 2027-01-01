// Blink modules/encoding/text_encoder.cc. encodeInto counts UTF-16 code
// units read and UTF-8 bytes written, never a partial scalar.
use super::*;
use boa_engine::object::ObjectInitializer;

#[derive(JsData, Trace, Finalize)]
struct Encoder;

fn check(this: &JsValue) -> JsResult<()> {
    if this.as_object().is_some_and(|o| o.is::<Encoder>()) {
        Ok(())
    } else {
        Err(invalid().into())
    }
}

fn encode_into(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    check(this)?;
    if args.len() < 2 {
        return Err(invalid().into());
    }
    let text = args[0].to_string(cx)?;
    let view = JsUint8Array::from_object(args[1].as_object().ok_or_else(invalid)?)?;
    let buffer = JsArrayBuffer::from_object(view.buffer(cx)?.as_object().ok_or_else(invalid)?)
        .map_err(|_| JsNativeError::typ().with_message("Failed to execute 'encodeInto' on 'TextEncoder': The provided Uint8Array value must not be shared."))?;
    if !buffer.borrow().data().is_fixed_len() {
        return Err(JsNativeError::typ().with_message("Failed to execute 'encodeInto' on 'TextEncoder': The provided Uint8Array value must not be resizable.").into());
    }
    let start = view.byte_offset(cx)?;
    let end = start + view.byte_length(cx)?;
    let (mut read, mut written) = (0usize, 0usize);
    if let Some(mut bytes) = buffer.data_mut() {
        let dest = bytes.get_mut(start..end).ok_or_else(invalid)?;
        for c in char::decode_utf16(text.iter()).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)) {
            if written + c.len_utf8() > dest.len() {
                break;
            }
            c.encode_utf8(&mut dest[written..]);
            written += c.len_utf8();
            read += c.len_utf16();
        }
    }
    Ok(ObjectInitializer::new(cx)
        .property(js_string!("read"), read, Attribute::all())
        .property(js_string!("written"), written, Attribute::all())
        .build()
        .into())
}

impl Class for Encoder {
    const NAME: &'static str = "TextEncoder";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Ok(Self)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let get = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, _| {
                check(this)?;
                Ok(js_string!("utf-8").into())
            }),
        )
        .build();
        class
            .property(
                JsSymbol::to_string_tag(),
                js_string!("TextEncoder"),
                Attribute::CONFIGURABLE,
            )
            .accessor(js_string!("encoding"), Some(get), None, ACCESS)
            .method(
                js_string!("encode"),
                0,
                NativeFunction::from_fn_ptr(|this, args, cx| {
                    check(this)?;
                    let input = args.get_or_undefined(0);
                    let text = if input.is_undefined() {
                        String::new()
                    } else {
                        input.to_string(cx)?.to_std_string_lossy()
                    };
                    Ok(
                        JsUint8Array::from_array_buffer(array_buffer(text.as_bytes(), cx)?, cx)?
                            .into(),
                    )
                }),
            )
            .method(
                js_string!("encodeInto"),
                2,
                NativeFunction::from_fn_ptr(encode_into),
            );
        Ok(())
    }
}
pub fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Encoder>()
}
