// Blink modules/encoding/text_{encoder,decoder}_stream.cc and
// core/streams/text_decoder_transformer.cc.
use super::super::decoder::TextDecoder;
use super::*;

#[derive(Trace, Finalize)]
enum Codec {
    Encode(Option<u16>),
    Decode(Box<TextDecoder>),
}
type State = Gc<GcRefCell<Codec>>;

#[derive(Trace, Finalize, JsData)]
struct CodecStream<const ENCODE: bool> {
    state: State,
    pair: transform::Transform,
}

// Preserve raw UTF-16 code units across writes. Only the last unpaired
// high surrogate can still be completed by the next non-empty input.
fn encode(pending: &mut Option<u16>, input: impl Iterator<Item = u16>, flush: bool) -> String {
    let mut chars = char::decode_utf16(pending.take().into_iter().chain(input)).peekable();
    let mut text = String::new();
    while let Some(c) = chars.next() {
        match c {
            Ok(c) => text.push(c),
            Err(e) if !flush && e.unpaired_surrogate() <= 0xdbff && chars.peek().is_none() => {
                *pending = Some(e.unpaired_surrogate());
            }
            Err(_) => text.push(char::REPLACEMENT_CHARACTER),
        }
    }
    text
}

fn algorithm<const ENCODE: bool>(state: &State, flush: bool) -> NativeFunction {
    NativeFunction::from_copy_closure_with_captures(
        move |_, args, state: &State, cx| {
            let chunk = args.get_or_undefined(0);
            let control = args.get_or_undefined(usize::from(!flush));
            let output = if ENCODE {
                // ToString can invoke an author callback.
                let input = if flush {
                    JsString::default()
                } else {
                    chunk.to_string(cx)?
                };
                let text = {
                    let mut state = state.borrow_mut();
                    let Codec::Encode(pending) = &mut *state else {
                        unreachable!()
                    };
                    encode(pending, input.iter(), flush)
                };
                if text.is_empty() {
                    return Ok(undefined());
                }
                JsUint8Array::from_array_buffer(array_buffer(text.as_bytes(), cx)?, cx)?.into()
            } else {
                let source = if flush {
                    None
                } else {
                    Some(data::source(chunk.as_object().ok_or_else(bad)?, cx)?.ok_or_else(bad)?)
                };
                let mut state = state.borrow_mut();
                let Codec::Decode(decoder) = &mut *state else {
                    unreachable!()
                };
                let text = if let Some((buffer, range)) = source {
                    let guard = buffer.data();
                    let bytes = guard
                        .as_deref()
                        .and_then(|b| b.get(range))
                        .unwrap_or_default();
                    decoder.decode(bytes, true)?
                } else {
                    decoder.decode(&[], false)?
                };
                if text.as_string().is_some_and(|s| s.is_empty()) {
                    return Ok(undefined());
                }
                text
            };
            transform::enqueue_native(control, output, cx)?;
            Ok(undefined())
        },
        state.clone(),
    )
}

impl<const ENCODE: bool> Class for CodecStream<ENCODE> {
    const NAME: &'static str = if ENCODE {
        "TextEncoderStream"
    } else {
        "TextDecoderStream"
    };
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let codec = if ENCODE {
            Codec::Encode(None)
        } else {
            Codec::Decode(Box::new(TextDecoder::data_constructor(target, args, cx)?))
        };
        let state = Gc::new(GcRefCell::new(codec));
        let pair = transform::native(
            algorithm::<ENCODE>(&state, false),
            algorithm::<ENCODE>(&state, true),
            cx,
        )?;
        Ok(Self { state, pair })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        let keys: &[&str] = if ENCODE {
            &["encoding", "readable", "writable"]
        } else {
            &["encoding", "fatal", "ignoreBOM", "readable", "writable"]
        };
        for &key in keys {
            get(
                class,
                key,
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = this.as_object().ok_or_else(bad)?;
                    let s = obj.downcast_ref::<Self>().ok_or_else(bad)?;
                    Ok(match key {
                        "readable" => s.pair.readable.clone(),
                        "writable" => s.pair.writable.clone(),
                        _ => match &*s.state.borrow() {
                            Codec::Encode(_) => js_string!("utf-8").into(),
                            Codec::Decode(d) => d.attribute(key),
                        },
                    })
                }),
            );
        }
        Ok(())
    }
}

pub(super) fn utf8_decoder(cx: &mut Context) -> JsResult<transform::Transform> {
    let state = Gc::new(GcRefCell::new(Codec::Decode(Box::new(
        TextDecoder::data_constructor(&undefined(), &[], cx)?,
    ))));
    transform::native(
        algorithm::<false>(&state, false),
        algorithm::<false>(&state, true),
        cx,
    )
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<CodecStream<true>>()?;
    cx.register_global_class::<CodecStream<false>>()
}

#[test]
#[ignore = "run upstream/compare-encoder.sh with the verified Chromium sources"]
fn blink_chunk_boundaries() {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(std::env::var_os("BLINK_ENCODER_VECTORS").unwrap()).unwrap();
    let mut count = 0;
    for line in BufReader::new(file).lines() {
        let line = line.unwrap();
        let mut fields = line.split_whitespace().map(|s| s.parse::<u16>().unwrap());
        let previous = fields.next().unwrap();
        let mut pending = (previous != 0).then_some(previous);
        let len = usize::from(fields.next().unwrap());
        let text = encode(&mut pending, fields.by_ref().take(len), false);
        assert_eq!(
            pending.unwrap_or_default(),
            fields.next().unwrap(),
            "{line}"
        );
        assert!(text.bytes().map(u16::from).eq(fields), "{line}");
        count += 1;
    }
    assert_eq!(count, 216608);
    eprintln!("{count} matching Blink UTF-16 chunk boundary decisions");
}
