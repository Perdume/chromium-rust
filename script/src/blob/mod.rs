// Memory-backed File API. No path in a File name is ever opened.
mod data;
pub(crate) use data::source;
mod decoder;
mod encoder;
pub(crate) mod streams;
use boa_engine::{
    Context, JsArgs, JsData, JsNativeError, JsResult, JsString, JsSymbol, JsValue, NativeFunction,
    builtins::promise::ResolvingFunctions,
    class::{Class, ClassBuilder},
    js_string,
    object::{
        FunctionObjectBuilder, JsObject,
        builtins::{JsArrayBuffer, JsDate, JsPromise, JsUint8Array},
    },
    property::Attribute,
};
use boa_gc::{Finalize, Trace};
use data::{Data, Part, normalize_type};

const GLOBAL: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
const ACCESS: Attribute = Attribute::ENUMERABLE.union(Attribute::CONFIGURABLE);

fn invalid() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid File API argument or receiver")
}

#[derive(JsData, Trace, Finalize)]
struct Blob(#[unsafe_ignore_trace] Data);

#[derive(JsData, Trace, Finalize)]
struct File {
    #[unsafe_ignore_trace]
    data: Data,
    name: String,
    modified: i64,
}

pub(crate) fn from_bytes(bytes: Vec<u8>, kind: &str, cx: &mut Context) -> JsResult<JsValue> {
    Ok(Blob::from_data(Blob(Data::owned(bytes, kind.to_owned())), cx)?.into())
}

pub(crate) fn data(object: &JsObject) -> Option<Data> {
    if let Some(blob) = object.downcast_ref::<Blob>() {
        return Some(blob.0.clone());
    }
    object.downcast_ref::<File>().map(|f| f.data.clone())
}

// FormData::CreateFileFromBlob keeps the original File unless renamed.
pub fn form_file(
    value: &JsValue,
    filename: &JsValue,
    cx: &mut Context,
) -> JsResult<Option<JsObject>> {
    let Some(obj) = value.as_object() else {
        return Ok(None);
    };
    let Some(data) = data(&obj) else {
        return Ok(None);
    };
    let name = if filename.is_undefined() {
        if obj.is::<File>() {
            return Ok(Some(obj));
        }
        "blob".into()
    } else {
        filename.to_string(cx)?.to_std_string_lossy()
    };
    let modified = obj
        .downcast_ref::<File>()
        .map_or_else(|| cx.clock().system_time_millis(), |f| f.modified);
    Ok(Some(File::from_data(
        File {
            data,
            name,
            modified,
        },
        cx,
    )?))
}

fn parts(input: &JsValue, cx: &mut Context) -> JsResult<Vec<Part>> {
    let method = input
        .as_object()
        .ok_or_else(invalid)?
        .get(JsSymbol::iterator(), cx)?;
    crate::sequence::sequence(input, &method, cx, Part::convert)
}

fn content_type(input: &JsValue, cx: &mut Context) -> JsResult<String> {
    if input.is_undefined() {
        return Ok(String::new());
    }
    Ok(normalize_type(input.to_string(cx)?.to_std_string_lossy()))
}

fn options(
    parts: Vec<Part>,
    value: &JsValue,
    file: bool,
    cx: &mut Context,
) -> JsResult<(Data, Option<i64>)> {
    let mut native = false;
    let mut kind = String::new();
    let mut modified = None;
    if !value.is_null_or_undefined() {
        let bag = value.as_object().ok_or_else(invalid)?;
        let endings = bag.get(js_string!("endings"), cx)?;
        if !endings.is_undefined() {
            native = match endings.to_string(cx)?.to_std_string_lossy().as_str() {
                "native" => true,
                "transparent" => false,
                _ => return Err(invalid().into()),
            };
        }
        kind = content_type(&bag.get(js_string!("type"), cx)?, cx)?;
        if file {
            let time = bag.get(js_string!("lastModified"), cx)?;
            if !time.is_undefined() {
                // Web IDL long long truncates, then wraps modulo 2^64.
                let n = time.to_number(cx)?.trunc() % 18446744073709551616.0;
                modified = Some(if n < 0.0 {
                    (-(n.abs() as i128)) as i64
                } else {
                    n as u64 as i64
                });
            }
        }
    }
    Ok((Data::new(parts, kind, native)?, modified))
}

pub(crate) fn array_buffer(bytes: &[u8], cx: &mut Context) -> JsResult<JsArrayBuffer> {
    let result = JsArrayBuffer::new(bytes.len(), cx)?;
    result.data_mut().unwrap().copy_from_slice(bytes);
    Ok(result)
}

struct Read {
    source: Data,
    method: &'static str,
    functions: ResolvingFunctions,
}

impl Read {
    fn result(&self, cx: &mut Context) -> JsResult<JsValue> {
        let bytes = self.source.bytes();
        Ok(match self.method {
            "text" => {
                let raw = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
                JsString::from(String::from_utf8_lossy(raw).as_ref()).into()
            }
            "arrayBuffer" => array_buffer(bytes, cx)?.into(),
            "bytes" => JsUint8Array::from_array_buffer(array_buffer(bytes, cx)?, cx)?.into(),
            _ => unreachable!(),
        })
    }
    fn finish(&self, cx: &mut Context) -> JsResult<JsValue> {
        let (func, value) = match self.result(cx) {
            Ok(v) => (&self.functions.resolve, v),
            Err(e) => (&self.functions.reject, e.into_opaque(cx)?),
        };
        func.call(&JsValue::undefined(), &[value], cx)
    }
}

fn slice(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let blob = this
        .as_object()
        .and_then(|o| data(&o))
        .ok_or_else(invalid)?;
    let index = |i, default, cx: &mut Context| -> JsResult<i64> {
        let arg = args.get_or_undefined(i);
        if arg.is_undefined() {
            Ok(default)
        } else {
            Ok(arg.to_number(cx)?.round_ties_even() as i64)
        }
    };
    let start = index(0, 0, cx)?;
    let end = index(1, i64::MAX, cx)?;
    let kind = content_type(args.get_or_undefined(2), cx)?;
    Ok(Blob::from_data(Blob(blob.slice(start, end, kind)), cx)?.into())
}

impl Class for Blob {
    const NAME: &'static str = "Blob";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let input = args.get_or_undefined(0);
        let parts = if input.is_undefined() {
            Vec::new()
        } else {
            parts(input, cx)?
        };
        Ok(Self(options(parts, args.get_or_undefined(1), false, cx)?.0))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("Blob"),
            Attribute::CONFIGURABLE,
        );
        for key in ["size", "type"] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let d = this
                        .as_object()
                        .and_then(|o| data(&o))
                        .ok_or_else(invalid)?;
                    Ok(if key == "size" {
                        d.bytes().len().into()
                    } else {
                        JsString::from(d.kind).into()
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        class.method(js_string!("slice"), 0, NativeFunction::from_fn_ptr(slice));
        for method in ["stream", "textStream"] {
            class.method(
                JsString::from(method),
                0,
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let source = this
                        .as_object()
                        .and_then(|o| data(&o))
                        .ok_or_else(invalid)?;
                    streams::from_blob(source, method == "textStream", cx)
                }),
            );
        }
        for method in ["text", "arrayBuffer", "bytes"] {
            class.method(
                JsString::from(method),
                0,
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let Some(source) = this.as_object().and_then(|o| data(&o)) else {
                        return Ok(JsPromise::reject(invalid(), cx)?.into());
                    };
                    let (promise, functions) = JsPromise::new_pending(cx);
                    let read = Read {
                        source,
                        method,
                        functions,
                    };
                    crate::timers::queue_task(cx, move |cx| read.finish(cx));
                    Ok(promise.into())
                }),
            );
        }
        Ok(())
    }
}

impl Class for File {
    const NAME: &'static str = "File";
    const LENGTH: usize = 2;
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        if args.len() < 2 {
            return Err(invalid().into());
        }
        let parts = parts(&args[0], cx)?;
        let name = args[1].to_string(cx)?.to_std_string_lossy();
        let (data, time) = options(parts, args.get_or_undefined(2), true, cx)?;
        Ok(Self {
            data,
            name,
            modified: time.unwrap_or_else(|| cx.clock().system_time_millis()),
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("File"),
            Attribute::CONFIGURABLE,
        );
        for key in [
            "name",
            "lastModified",
            "lastModifiedDate",
            "webkitRelativePath",
        ] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let obj = this.as_object().ok_or_else(invalid)?;
                    let f = obj.downcast_ref::<File>().ok_or_else(invalid)?;
                    Ok(match key {
                        "name" => JsString::from(f.name.as_str()).into(),
                        "lastModified" => (f.modified as f64).into(),
                        "lastModifiedDate" => {
                            let d = JsDate::new(cx);
                            d.set_time(f.modified as f64, cx)?;
                            d.into()
                        }
                        _ => js_string!().into(),
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        Ok(())
    }
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Blob>()?;
    cx.register_global_class::<File>()?;
    let file = cx.get_global_class::<File>().unwrap();
    let blob = cx.get_global_class::<Blob>().unwrap();
    file.prototype().set_prototype(Some(blob.prototype()));
    file.constructor().set_prototype(Some(blob.constructor()));
    streams::install(cx)?;
    encoder::install(cx)?;
    decoder::install(cx)
}

// Structured clone creates a new wrapper while sharing immutable bytes.
pub fn clone_object(obj: &JsObject, cx: &mut Context) -> JsResult<Option<JsObject>> {
    if let Some(f) = obj.downcast_ref::<File>() {
        return File::from_data(
            File {
                data: f.data.clone(),
                name: f.name.clone(),
                modified: f.modified,
            },
            cx,
        )
        .map(Some);
    }
    if let Some(b) = obj.downcast_ref::<Blob>() {
        return Blob::from_data(Blob(b.0.clone()), cx).map(Some);
    }
    Ok(None)
}

use boa_engine::builtins::typed_array::TypedArrayKind;
pub(crate) fn typed_constructor(kind: TypedArrayKind, cx: &Context) -> JsObject {
    use TypedArrayKind::*;
    let c = cx.intrinsics().constructors();
    match kind {
        Int8 => c.typed_int8_array(),
        Uint8 => c.typed_uint8_array(),
        Uint8Clamped => c.typed_uint8clamped_array(),
        Int16 => c.typed_int16_array(),
        Uint16 => c.typed_uint16_array(),
        Int32 => c.typed_int32_array(),
        Uint32 => c.typed_uint32_array(),
        Float16 => c.typed_float16_array(),
        Float32 => c.typed_float32_array(),
        Float64 => c.typed_float64_array(),
        BigInt64 => c.typed_bigint64_array(),
        BigUint64 => c.typed_biguint64_array(),
    }
    .constructor()
}

pub(crate) fn file_parts(obj: &JsObject) -> (String, Data) {
    let f = obj.downcast_ref::<File>().expect("FormData stores Files");
    (f.name.clone(), f.data.clone())
}

pub(crate) fn file_from_bytes(
    name: String,
    kind: String,
    bytes: Vec<u8>,
    cx: &mut Context,
) -> JsResult<JsObject> {
    File::from_data(
        File {
            name,
            data: Data::owned(bytes, normalize_type(kind)),
            modified: cx.clock().system_time_millis(),
        },
        cx,
    )
}
