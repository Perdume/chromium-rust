// FetchManager::Loader and BodyStreamBuffer. The host delivers decoded
// bytes independently of the document's reader, including while locked.
// Keep a weak hook so a retained signal cannot keep unread bytes alive.
use super::*;
use crate::events::abort;
use boa_gc::WeakGc;

#[derive(Trace, Finalize)]
pub(super) struct Attachment {
    id: Option<u64>,
    signal: JsObject,
    callback: JsObject,
}

fn attach(source: &Shared, id: Option<u64>, signal: &JsObject, cx: &mut Context) -> JsResult<()> {
    let callback: JsObject = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, weak: &WeakGc<GcRefCell<State>>, cx| {
                if let Some(s) = weak.upgrade() {
                    let reason = args.get_or_undefined(0).clone();
                    s.borrow_mut().aborted = Some(reason.clone());
                    fail(&s, reason, cx)?;
                }
                Ok(undefined())
            },
            WeakGc::new(source),
        ),
    )
    .build()
    .into();
    if let Some(reason) = abort::add_algorithm(signal, callback.clone()) {
        return Err(JsError::from_opaque(reason));
    }
    source.borrow_mut().download = Some(Attachment {
        id,
        signal: signal.clone(),
        callback,
    });
    Ok(())
}

// A cloned response has two distinct streams. Keep each branch abortable
// even if the other has drained the source and its own queue is still full.
pub(super) fn inherit(source: &Shared, branch: &Shared, cx: &mut Context) -> JsResult<()> {
    let signal = source
        .borrow()
        .download
        .as_ref()
        .map(|link| link.signal.clone());
    if let Some(signal) = signal {
        attach(branch, None, &signal, cx)?;
    }
    Ok(())
}

pub(super) fn release(source: &Shared, cx: &mut Context) {
    let attachment = source.borrow_mut().download.take();
    if let Some(link) = attachment {
        abort::remove_algorithm(&link.signal, &link.callback);
        if let Some(id) = link.id {
            crate::fetch::forget(id, cx)
        }
    }
}

pub(crate) fn create(id: u64, signal: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    let source = Gc::new(GcRefCell::new(State::default()));
    {
        let mut state = source.borrow_mut();
        state.started = true;
        state.bytes = true;
        state.internal = true;
    }
    attach(&source, Some(id), signal, cx)?;
    Ok(Stream::from_data(Stream(source), cx)?.into())
}

pub(crate) fn attach_buffered(
    value: &JsValue,
    signal: &JsObject,
    cx: &mut Context,
) -> JsResult<()> {
    attach(&stream(value)?, None, signal, cx)
}

pub(crate) fn push(value: &JsValue, chunk: &[u8], cx: &mut Context) -> JsResult<()> {
    let s = stream(value)?;
    if chunk.is_empty() || !s.borrow().open() {
        return Err(bad().into());
    }
    let buf = array_buffer(chunk, cx)?;
    {
        let mut st = s.borrow_mut();
        st.buffers.push_back(View {
            buf,
            start: 0,
            len: chunk.len(),
        });
        st.total += chunk.len() as f64;
    }
    bytes::drain(&s, cx)
}
pub(crate) fn finish(value: &JsValue, cx: &mut Context) -> JsResult<()> {
    let s = stream(value)?;
    s.borrow_mut().closing = true;
    bytes::drain(&s, cx)
}
pub(crate) fn error(value: &JsValue, reason: JsValue, cx: &mut Context) -> JsResult<()> {
    fail(&stream(value)?, reason, cx)
}
