// Blink core/fileapi/file_reader.cc and file_reader_data.cc.
// Only in-memory sources are exposed. The generation invalidates queued
// callbacks when abort() or a load handler starts another read.
use super::*;
use base64::prelude::{BASE64_STANDARD, Engine as _};

const EMPTY: u8 = 0;
const LOADING: u8 = 1;
const DONE: u8 = 2;
#[derive(Trace, Finalize, JsData)]
pub(super) struct Reader {
    pub data: JsObject,
    generation: u64,
    state: u8,
    result: JsValue,
    error: JsValue,
    finishing: bool,
}

fn object(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Reader>())
        .ok_or_else(|| invalid("Expected FileReader"))
}
fn fire(
    obj: &JsObject,
    key: &str,
    loaded: usize,
    total: Option<usize>,
    cx: &mut Context,
) -> JsResult<()> {
    let event = payload::progress(key, loaded, total, cx)?;
    dispatch(obj, obj, &event, true, None, cx)?;
    Ok(())
}

fn abort(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = object(this)?;
    {
        let mut reader = obj.downcast_mut::<Reader>().unwrap();
        if reader.state != LOADING || reader.finishing {
            return Ok(JsValue::undefined());
        }
        reader.state = DONE;
        reader.generation += 1;
        reader.error = event::exception("AbortError", cx)?.into_opaque(cx)?;
        reader.result = JsValue::null();
    }
    fire(&obj, "abort", 0, None, cx)?;
    if obj.downcast_ref::<Reader>().unwrap().state != LOADING {
        fire(&obj, "loadend", 0, None, cx)?;
    }
    Ok(JsValue::undefined())
}

fn convert(
    method: &str,
    bytes: &[u8],
    mime: &str,
    encoding: &str,
    cx: &mut Context,
) -> JsResult<JsValue> {
    Ok(match method {
        "readAsArrayBuffer" => crate::blob::array_buffer(bytes, cx)?.into(),
        "readAsDataURL" => {
            let kind = if mime.is_empty() {
                "application/octet-stream"
            } else {
                mime
            };
            JsString::from(format!(
                "data:{kind};base64,{}",
                BASE64_STANDARD.encode(bytes)
            ))
            .into()
        }
        "readAsBinaryString" => {
            JsString::from(bytes.iter().copied().map(char::from).collect::<String>()).into()
        }
        _ => {
            let codec = encoding_rs::Encoding::for_label_no_replacement(encoding.as_bytes())
                .unwrap_or(encoding_rs::UTF_8);
            JsString::from(codec.decode(bytes).0.as_ref()).into()
        }
    })
}

fn read(
    method: &'static str,
    this: &JsValue,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let obj = object(this)?;
    let blob = required(args, 0)?
        .as_object()
        .and_then(|o| crate::blob::data(&o))
        .ok_or_else(|| invalid("Expected Blob"))?;
    let encoding = if method == "readAsText" && !args.get_or_undefined(1).is_undefined() {
        args[1].to_string(cx)?.to_std_string_lossy()
    } else {
        String::new()
    };
    let generation = {
        let mut r = obj.downcast_mut::<Reader>().unwrap();
        if r.state == LOADING {
            return Err(exception::with_message(
                "InvalidStateError",
                Some("The object is already busy reading Blobs."),
                cx,
            )?);
        }
        r.generation += 1;
        r.state = LOADING;
        r.error = JsValue::null();
        r.result = JsValue::null();
        r.generation
    };
    // Each notification runs after the preceding listener's microtasks.
    let size = blob.bytes().len();
    for key in ["loadstart", "progress", "load", "loadend"] {
        if key == "progress" && size == 0 {
            continue;
        }
        let obj = obj.clone();
        let source = blob.clone();
        let encoding = encoding.clone();
        crate::timers::queue_task(cx, move |cx| {
            if obj.downcast_ref::<Reader>().unwrap().generation != generation {
                return Ok(JsValue::undefined());
            }
            if key == "progress" {
                obj.downcast_mut::<Reader>().unwrap().finishing = true;
            }
            let mut name = key;
            if key == "load" {
                let result = convert(method, source.bytes(), &source.kind, &encoding, cx);
                let mut r = obj.downcast_mut::<Reader>().unwrap();
                r.state = DONE;
                r.finishing = false;
                match result {
                    Ok(v) => r.result = v,
                    Err(e) => {
                        r.error = e.into_opaque(cx)?;
                        name = "error";
                    }
                }
            }
            fire(
                &obj,
                name,
                if key == "loadstart" { 0 } else { size },
                Some(size),
                cx,
            )?;
            Ok(JsValue::undefined())
        });
    }
    Ok(JsValue::undefined())
}

impl Class for Reader {
    const NAME: &'static str = "FileReader";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Ok(Self {
            data: Target::from_data(Target::default(), cx)?,
            generation: 0,
            state: EMPTY,
            result: JsValue::null(),
            error: JsValue::null(),
            finishing: false,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            boa_engine::JsSymbol::to_string_tag(),
            js_string!("FileReader"),
            Attribute::CONFIGURABLE,
        );
        for (key, n) in [("EMPTY", EMPTY), ("LOADING", LOADING), ("DONE", DONE)] {
            class
                .static_property(JsString::from(key), n, Attribute::ENUMERABLE)
                .property(JsString::from(key), n, Attribute::ENUMERABLE);
        }
        for key in ["readyState", "error", "result"] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = object(this)?;
                    let r = obj.downcast_ref::<Reader>().unwrap();
                    Ok(match key {
                        "readyState" => r.state.into(),
                        "error" => r.error.clone(),
                        _ => r.result.clone(),
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        for name in [
            "readAsText",
            "readAsArrayBuffer",
            "readAsBinaryString",
            "readAsDataURL",
        ] {
            class.method(
                JsString::from(name),
                1,
                NativeFunction::from_copy_closure(move |this, args, cx| read(name, this, args, cx)),
            );
        }
        class.method(js_string!("abort"), 0, NativeFunction::from_fn_ptr(abort));
        Ok(())
    }
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Reader>()?;
    let class = cx.get_global_class::<Reader>().unwrap();
    let base = cx.get_global_class::<Target>().unwrap();
    class.constructor().set_prototype(Some(base.constructor()));
    let proto = class.prototype();
    proto.set_prototype(Some(base.prototype()));
    for key in ["loadstart", "progress", "load", "abort", "error", "loadend"] {
        handler(&proto, key, cx)?;
    }
    Ok(())
}
