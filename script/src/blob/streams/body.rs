// Fetch BodyStreamBuffer, ReadableStreamBytesConsumer and FetchDataLoader.
// A body is null or the actual stream returned by the body getter. Internal
// reads bypass mutable JS prototypes and use the stream's real reader lock.
use super::*;
use boa_engine::object::builtins::{JsDataView, JsSharedArrayBuffer, JsTypedArray};

// Response takes MaybeShared<ArrayBufferView>. The Blob and encoding
// constructors have separate Web IDL conversion rules.
fn shared_view(obj: &JsObject, cx: &mut Context) -> JsResult<Option<Vec<u8>>> {
    let (buf, offset, len) = if let Ok(view) = JsTypedArray::from_object(obj.clone()) {
        (
            view.buffer(cx)?,
            view.byte_offset(cx)?,
            view.byte_length(cx)?,
        )
    } else if let Ok(view) = JsDataView::from_object(obj.clone()) {
        let buf = view.buffer(cx)?;
        if !buf
            .as_object()
            .is_some_and(|o| JsSharedArrayBuffer::from_object(o).is_ok())
        {
            return Ok(None);
        }
        (
            buf,
            view.byte_offset(cx)? as usize,
            view.byte_length(cx)? as usize,
        )
    } else {
        return Ok(None);
    };
    let Ok(buffer) = JsSharedArrayBuffer::from_object(buf.as_object().ok_or_else(bad)?) else {
        return Ok(None);
    };
    let bytes = buffer
        .copy_fixed_range(offset..offset.checked_add(len).ok_or_else(range)?)
        .ok_or_else(bad)?;
    Ok(Some(bytes))
}

pub(crate) fn from_bytes(bytes: Vec<u8>, cx: &mut Context) -> JsResult<JsValue> {
    from_blob(Data::owned(bytes, String::new()), false, cx)
}

pub(crate) fn extract(value: &JsValue, cx: &mut Context) -> JsResult<(JsValue, String)> {
    if value.is_null_or_undefined() {
        return Ok((JsValue::null(), String::new()));
    }
    if let Some(obj) = value.as_object() {
        if obj.is::<Stream>() {
            return Ok((value.clone(), String::new()));
        }
        if let Some(bytes) = shared_view(&obj, cx)? {
            return Ok((
                from_blob(Data::owned(bytes, String::new()), false, cx)?,
                String::new(),
            ));
        }
        if let Some((bytes, mime)) = crate::web_url::encode_body(&obj)? {
            return Ok((
                from_blob(Data::owned(bytes, String::new()), false, cx)?,
                mime,
            ));
        }
    }
    let (data, mime) = match Part::convert(value, cx)? {
        Part::Blob(blob) => {
            let mime = blob.kind.clone();
            (blob, mime)
        }
        Part::Text(s) => (
            Data::owned(s.into_bytes(), String::new()),
            "text/plain;charset=UTF-8".into(),
        ),
        part => (Data::new(vec![part], String::new(), false)?, String::new()),
    };
    Ok((from_blob(data, false, cx)?, mime))
}

pub(crate) fn used(body: &JsValue) -> bool {
    stream(body).is_ok_and(|s| s.borrow().disturbed)
}

fn available(body: &JsValue) -> JsResult<Shared> {
    let s = stream(body)?;
    if s.borrow().disturbed || s.borrow().reader.is_some() {
        return Err(JsNativeError::typ()
            .with_message("Response body is locked or already used")
            .into());
    }
    Ok(s)
}

pub(crate) fn check(body: &JsValue) -> JsResult<()> {
    if !body.is_null() {
        available(body)?;
    }
    Ok(())
}

// BodyStreamBuffer::DrainAsFormData and Tee. Byte-backed request bodies
// have a replayable source. Consume the old stream and share its immutable
// storage between independent branches, without invoking user JS readers.
fn drain(body: &JsValue, cx: &mut Context) -> JsResult<Data> {
    let s = available(body)?;
    let data = {
        let st = s.borrow();
        let input = st.blob.as_ref().ok_or_else(bad)?;
        if !st.readable() || !st.bytes || input.position != 0 {
            return Err(bad().into());
        }
        input.data.clone()
    };
    Reader::<false>::create(body, cx)?;
    s.borrow_mut().disturbed = true;
    close(&s, false, cx)?;
    Ok(data)
}

pub(crate) fn split_request(
    body: &JsValue,
    streaming: bool,
    cx: &mut Context,
) -> JsResult<[JsValue; 2]> {
    if body.is_null() || streaming {
        return split(body, cx);
    }
    let data = drain(body, cx)?;
    Ok([
        from_blob(data.clone(), false, cx)?,
        from_blob(data, false, cx)?,
    ])
}

pub(crate) fn upload(body: &JsValue, cx: &mut Context) -> JsResult<String> {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let data = drain(body, cx)?;
    if data.bytes().len() > 4_000_000 {
        return Err(bad().into());
    }
    Ok(BASE64_STANDARD.encode(data.bytes()))
}

pub(crate) fn split(body: &JsValue, cx: &mut Context) -> JsResult<[JsValue; 2]> {
    if body.is_null() {
        return Ok([JsValue::null(), JsValue::null()]);
    }
    available(body)?;
    tee::branches(body, true, cx)
}

#[derive(Trace, Finalize)]
struct Load {
    source: Shared,
    functions: ResolvingFunctions,
    #[unsafe_ignore_trace]
    method: &'static str,
    mime: String,
    bytes: GcRefCell<Vec<u8>>,
}

fn convert(method: &str, mime: &str, bytes: Vec<u8>, cx: &mut Context) -> JsResult<JsValue> {
    match method {
        "arrayBuffer" => Ok(array_buffer(&bytes, cx)?.into()),
        "bytes" => Ok(JsUint8Array::from_array_buffer(array_buffer(&bytes, cx)?, cx)?.into()),
        "blob" => Ok(Blob::from_data(
            Blob(Data::owned(bytes, normalize_type(mime.to_owned()))),
            cx,
        )?
        .into()),
        "formData" => crate::web_url::decode_form(mime, &bytes, cx),
        "text" | "json" => {
            let text = JsString::from(
                String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))
                    .as_ref(),
            );
            if method == "json" {
                crate::fetch::parse_json(text.into(), cx)
            } else {
                Ok(text.into())
            }
        }
        _ => unreachable!(),
    }
}

fn read(load: &Gc<Load>, cx: &mut Context) -> JsResult<()> {
    let pending = match reader::read_from(&load.source, None, true, cx) {
        Ok(p) => p,
        Err(_) => return finish(load, false, cx),
    };
    deferred::observe(pending, load.clone(), received, cx)
}

// Like BodyConsumerBase::RunLater, enqueue completion separately from the
// stream's promise reactions. Blink maps loading failures to a TypeError.
fn finish(load: &Gc<Load>, ok: bool, cx: &mut Context) -> JsResult<()> {
    let load = load.clone();
    crate::timers::queue_task(cx, move |cx| {
        let bytes = std::mem::take(&mut *load.bytes.borrow_mut());
        let result = if ok {
            convert(load.method, &load.mime, bytes, cx)
        } else if let Some(reason) = load.source.borrow().aborted.clone() {
            Err(JsError::from_opaque(reason))
        } else {
            Err(JsNativeError::typ().with_message("Failed to fetch").into())
        };
        let (f, v) = match result {
            Ok(v) => (&load.functions.resolve, v),
            Err(e) => (&load.functions.reject, e.into_opaque(cx)?),
        };
        f.call(&undefined(), &[v], cx)
    });
    Ok(())
}

pub(crate) fn text_stream(body: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if body.is_null() {
        return from_blob(Data::owned(vec![], String::new()), true, cx);
    }
    available(body)?;
    let pair = codec::utf8_decoder(cx)?;
    pipe::through(body, &pair.writable, cx)?;
    Ok(pair.readable.clone())
}

fn received(load: &Gc<Load>, item: Result<JsValue, JsValue>, cx: &mut Context) -> JsResult<()> {
    let next = || -> JsResult<()> {
        let item = item.map_err(JsError::from_opaque)?;
        if option(&item, "done", cx)?.to_boolean() {
            return finish(load, true, cx);
        }
        let chunk = option(&item, "value", cx)?;
        let obj = chunk.as_object().ok_or_else(bad)?;
        JsUint8Array::from_object(obj.clone())?;
        if let Some(shared) = shared_view(&obj, cx)? {
            let mut bytes = load.bytes.borrow_mut();
            bytes.try_reserve(shared.len()).map_err(|_| range())?;
            bytes.extend_from_slice(&shared);
        } else {
            let view = View::parse(&chunk, cx)?;
            let guard = view.buf.data().ok_or_else(bad)?;
            let slice = guard
                .get(view.start..view.start + view.len)
                .ok_or_else(bad)?;
            let mut bytes = load.bytes.borrow_mut();
            bytes.try_reserve(slice.len()).map_err(|_| range())?;
            bytes.extend_from_slice(slice);
        }
        read(load, cx)
    };
    next().or_else(|_| finish(load, false, cx))
}

pub(crate) fn consume(
    body: &JsValue,
    method: &'static str,
    mime: String,
    cx: &mut Context,
) -> JsResult<JsValue> {
    if body.is_null() {
        let value = convert(method, &mime, vec![], cx)?;
        return Ok(JsPromise::resolve(value, cx)?.into());
    }
    let source = stream(body)?;
    if let Some(reason) = source.borrow().aborted.clone() {
        return Err(JsError::from_opaque(reason));
    }
    available(body)?;
    let _reader = Reader::<false>::create(body, cx)?;
    let (promise, functions) = JsPromise::new_pending(cx);
    let load = Gc::new(Load {
        source,
        functions,
        method,
        mime,
        bytes: GcRefCell::new(vec![]),
    });
    read(&load, cx)?;
    Ok(promise.into())
}

pub(crate) fn is_stream(value: &JsValue) -> bool {
    value.as_object().is_some_and(|o| o.is::<Stream>())
}

// Blink replaces the source Request's stream with a locked, disturbed
// placeholder after successfully constructing a Request from it.
pub(crate) fn spent(cx: &mut Context) -> JsResult<JsValue> {
    let s = Gc::new(GcRefCell::new(State::default()));
    {
        let mut st = s.borrow_mut();
        st.bytes = true;
        st.started = true;
        st.closed = true;
        st.disturbed = true;
    }
    let value: JsValue = Stream::from_data(Stream(s), cx)?.into();
    Reader::<false>::create(&value, cx)?;
    Ok(value)
}
