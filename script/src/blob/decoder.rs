// Blink modules/encoding/text_decoder.cc. Keep a codec only while streaming.
// encoding_rs supplies the WHATWG label tables and incremental decoders.
use super::*;
use encoding_rs::{DecoderResult, Encoding, UTF_8};

#[derive(JsData, Trace, Finalize)]
pub(super) struct TextDecoder {
    #[unsafe_ignore_trace]
    encoding: &'static Encoding,
    #[unsafe_ignore_trace]
    codec: Option<encoding_rs::Decoder>,
    fatal: bool,
    ignore_bom: bool,
}

fn option(bag: &JsValue, key: &'static str, cx: &mut Context) -> JsResult<bool> {
    if bag.is_null_or_undefined() {
        return Ok(false);
    }
    Ok(bag
        .as_object()
        .ok_or_else(invalid)?
        .get(JsString::from(key), cx)?
        .to_boolean())
}

impl TextDecoder {
    pub(super) fn attribute(&self, key: &str) -> JsValue {
        match key {
            "encoding" => JsString::from(self.encoding.name().to_ascii_lowercase()).into(),
            "fatal" => self.fatal.into(),
            _ => self.ignore_bom.into(),
        }
    }

    pub(super) fn decode(&mut self, bytes: &[u8], stream: bool) -> JsResult<JsValue> {
        let mut codec = self.codec.take().unwrap_or_else(|| {
            if self.ignore_bom {
                self.encoding.new_decoder_without_bom_handling()
            } else {
                self.encoding.new_decoder_with_bom_removal()
            }
        });
        let mut output = String::new();
        let overflow =
            || JsNativeError::range().with_message("Buffer size exceeds maximum heap object size.");
        let size = codec
            .max_utf8_buffer_length(bytes.len())
            .ok_or_else(overflow)?;
        output.try_reserve(size).map_err(|_| overflow())?;
        let malformed = if self.fatal {
            let (status, _) =
                codec.decode_to_string_without_replacement(bytes, &mut output, !stream);
            match status {
                DecoderResult::InputEmpty => false,
                DecoderResult::Malformed(..) => true,
                DecoderResult::OutputFull => return Err(overflow().into()),
            }
        } else {
            let (status, _, _) = codec.decode_to_string(bytes, &mut output, !stream);
            if status == encoding_rs::CoderResult::OutputFull {
                return Err(overflow().into());
            }
            false
        };
        if stream {
            self.codec = Some(codec);
        }
        if malformed {
            return Err(JsNativeError::typ()
                .with_message("The encoded data was not valid.")
                .into());
        }
        Ok(JsString::from(output).into())
    }
}

fn decode(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = this
        .as_object()
        .filter(|o| o.is::<TextDecoder>())
        .ok_or_else(invalid)?;
    let first = args.get_or_undefined(0);
    let source = if first.is_undefined() {
        None
    } else {
        let obj = first.as_object().ok_or_else(invalid)?;
        if boa_engine::object::builtins::JsSharedArrayBuffer::from_object(obj.clone()).is_ok() {
            return Err(JsNativeError::typ().with_message("Failed to execute 'decode' on 'TextDecoder': parameter 1 is not of type 'ArrayBuffer'.").into());
        }
        Some(
            data::source(obj, cx)
                .map_err(|e| {
                    if let Some(native) = e.as_native() {
                        return native
                            .clone()
                            .with_message(format!(
                                "Failed to execute 'decode' on 'TextDecoder': {}",
                                native.message()
                            ))
                            .into();
                    }
                    e
                })?
                .ok_or_else(invalid)?,
        )
    };
    let stream = option(args.get_or_undefined(1), "stream", cx)?;
    let mut decoder = obj.downcast_mut::<TextDecoder>().unwrap();
    if let Some((buffer, range)) = source {
        let guard = buffer.data();
        let bytes = guard
            .as_deref()
            .and_then(|b| b.get(range))
            .unwrap_or_default();
        decoder.decode(bytes, stream)
    } else {
        decoder.decode(&[], stream)
    }
}

impl Class for TextDecoder {
    const NAME: &'static str = "TextDecoder";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let input = args.get_or_undefined(0);
        let label = if input.is_undefined() {
            None
        } else {
            Some(input.to_string(cx)?.to_std_string_lossy())
        };
        let options = args.get_or_undefined(1);
        let fatal = option(options, "fatal", cx)?;
        let ignore_bom = option(options, "ignoreBOM", cx)?;
        let encoding = if let Some(label) = label {
            Encoding::for_label_no_replacement(label.as_bytes()).ok_or_else(|| {
                JsNativeError::range().with_message(format!(
                    "The encoding label provided ('{label}') is invalid."
                ))
            })?
        } else {
            UTF_8
        };
        Ok(Self {
            encoding,
            codec: None,
            fatal,
            ignore_bom,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("TextDecoder"),
            Attribute::CONFIGURABLE,
        );
        for key in ["encoding", "fatal", "ignoreBOM"] {
            let getter = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = this.as_object().ok_or_else(invalid)?;
                    let d = obj.downcast_ref::<TextDecoder>().ok_or_else(invalid)?;
                    Ok(d.attribute(key))
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(getter), None, ACCESS);
        }
        class.method(js_string!("decode"), 0, NativeFunction::from_fn_ptr(decode));
        Ok(())
    }
}
pub fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<TextDecoder>()
}
