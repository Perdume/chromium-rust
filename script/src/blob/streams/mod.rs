// Blink core/streams/readable_stream.cc and readable_stream_default_controller.cc.
// Never keep a state borrow while calling author code or resolving a promise.
pub(crate) mod body;
mod bytes;
mod codec;
mod deferred;
mod iteration;
pub(crate) mod network;
mod pipe;
mod reader;
mod strategy;
mod tee;
mod transform;
mod writable;
use super::*;
use boa_engine::{
    JsError,
    object::{ObjectInitializer, builtins::JsFunction},
};
use boa_gc::{Gc, GcRefCell};
use bytes::{IntoBuffer, View};
use reader::{Reader, Slot};
use std::collections::VecDeque;
type Shared = Gc<GcRefCell<State>>;

fn bad() -> JsNativeError {
    JsNativeError::typ().with_message("Invalid stream operation")
}
fn range() -> JsNativeError {
    JsNativeError::range().with_message("Invalid stream size")
}
fn undefined() -> JsValue {
    JsValue::undefined()
}
fn rejected(error: JsError, cx: &mut Context) -> JsResult<JsValue> {
    Ok(JsPromise::reject(error, cx)?.into())
}
fn promise(result: JsResult<JsPromise>, cx: &mut Context) -> JsResult<JsValue> {
    match result {
        Ok(p) => Ok(p.into()),
        Err(e) => rejected(e, cx),
    }
}
fn get(class: &mut ClassBuilder<'_>, key: &'static str, func: NativeFunction) {
    let f = FunctionObjectBuilder::new(class.context().realm(), func)
        .name(JsString::from(format!("get {key}")))
        .build();
    class.accessor(JsString::from(key), Some(f), None, ACCESS);
}
fn tag(class: &mut ClassBuilder<'_>, name: &'static str) {
    class.property(
        JsSymbol::to_string_tag(),
        JsString::from(name),
        Attribute::CONFIGURABLE,
    );
}
fn option(value: &JsValue, key: &'static str, cx: &mut Context) -> JsResult<JsValue> {
    if value.is_null_or_undefined() {
        Ok(undefined())
    } else {
        value
            .as_object()
            .ok_or_else(bad)?
            .get(JsString::from(key), cx)
    }
}
fn method(value: JsValue) -> JsResult<Option<JsObject>> {
    if value.is_undefined() {
        Ok(None)
    } else {
        Ok(Some(value.as_callable().ok_or_else(bad)?))
    }
}
fn object(value: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    if value.is_undefined() {
        Ok(JsObject::with_object_proto(cx.intrinsics()))
    } else {
        value.to_object(cx)
    }
}
fn invoke(
    f: Option<JsObject>,
    this: &JsValue,
    arg: JsValue,
    cx: &mut Context,
) -> JsResult<JsValue> {
    match f {
        None => Ok(undefined()),
        Some(f) => f.call(this, &[arg], cx),
    }
}
fn as_promise(out: JsResult<JsValue>, cx: &mut Context) -> JsResult<JsPromise> {
    match out {
        Ok(v) => JsPromise::resolve(v, cx),
        Err(e) => JsPromise::reject(e, cx),
    }
}

#[derive(JsData, Trace, Finalize)]
struct Stream(Shared);
#[derive(JsData, Trace, Finalize)]
struct Controller<const BYTES: bool>(Shared);
#[derive(Trace, Finalize)]
struct ReadTarget {
    functions: ResolvingFunctions,
    internal: bool,
}
#[derive(Trace, Finalize)]
struct Pending {
    result: Option<ReadTarget>,
    into: Option<IntoBuffer>,
}
struct Input {
    data: Data,
    position: usize,
    decoder: Option<encoding_rs::Decoder>,
}
#[derive(Trace, Finalize, Default)]
struct State {
    disturbed: bool,
    closed: bool,
    closing: bool,
    error: Option<JsValue>,
    reader: Option<Slot>,
    pending: VecDeque<Pending>,
    started: bool,
    pulling: bool,
    again: bool,
    high: f64,
    total: f64,
    queue: VecDeque<(JsValue, f64)>,
    source: JsValue,
    controller: JsValue,
    pull: Option<JsObject>,
    cancel: Option<JsObject>,
    size: Option<JsObject>,
    bytes: bool,
    internal: bool,
    auto: Option<usize>,
    buffers: VecDeque<View>,
    request: Option<JsObject>,
    #[unsafe_ignore_trace]
    blob: Option<Input>,
    download: Option<network::Attachment>,
    aborted: Option<JsValue>,
}
impl State {
    fn readable(&self) -> bool {
        !self.closed && self.error.is_none()
    }
    fn open(&self) -> bool {
        self.readable() && !self.closing
    }
    fn clear(&mut self) {
        self.pull = None;
        self.cancel = None;
        self.size = None;
        self.source = undefined();
        self.blob = None;
        self.queue.clear();
        self.buffers.clear();
        self.total = 0.;
    }
    fn should_pull(&self) -> bool {
        self.open()
            && self.started
            && (self.pending.iter().any(|r| r.result.is_some()) || self.high - self.total > 0.)
    }
}
fn stream(value: &JsValue) -> JsResult<Shared> {
    let obj = value.as_object().ok_or_else(bad)?;
    Ok(obj.downcast_ref::<Stream>().ok_or_else(bad)?.0.clone())
}

impl Class for Stream {
    const NAME: &'static str = "ReadableStream";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let source = object(args.get_or_undefined(0), cx)?;
        let strategy = object(args.get_or_undefined(1), cx)?;
        let size = strategy.get(js_string!("size"), cx)?;
        let high = strategy.get(js_string!("highWaterMark"), cx)?;
        let kind = source.get(js_string!("type"), cx)?;
        let bytes = !kind.is_undefined();
        let mut auto = None;
        let mut cancel = None;
        let mut start = None;
        let mut pull = None;
        if bytes {
            if kind.to_string(cx)? != js_string!("bytes") {
                return Err(JsNativeError::range()
                    .with_message("Failed to construct 'ReadableStream': Invalid type is specified")
                    .into());
            }
            let n = source.get(js_string!("autoAllocateChunkSize"), cx)?;
            if !n.is_undefined() {
                auto = Some(bytes::unsigned(&n, cx)?);
            }
            cancel = method(source.get(js_string!("cancel"), cx)?)?;
            pull = method(source.get(js_string!("pull"), cx)?)?;
            start = method(source.get(js_string!("start"), cx)?)?;
            let again = source.get(js_string!("type"), cx)?;
            if !again.is_undefined() && again.to_string(cx)? != js_string!("bytes") {
                return Err(bad().into());
            }
            if !size.is_undefined() {
                return Err(range().into());
            }
        }
        let size = method(size)?;
        let high = if high.is_undefined() {
            if bytes { 0. } else { 1. }
        } else {
            high.to_number(cx)?
        };
        if high < 0. || high.is_nan() {
            return Err(range().into());
        }
        if auto == Some(0) {
            return Err(bad().into());
        }
        if !bytes {
            pull = method(source.get(js_string!("pull"), cx)?)?;
            cancel = method(source.get(js_string!("cancel"), cx)?)?;
            start = method(source.get(js_string!("start"), cx)?)?;
        }
        let this: JsValue = source.into();
        let s = Gc::new(GcRefCell::new(State::default()));
        {
            let mut st = s.borrow_mut();
            st.source = this.clone();
            st.size = size;
            st.high = high;
            st.bytes = bytes;
            st.auto = auto;
            st.pull = pull;
            st.cancel = cancel;
        }
        let controller: JsValue = if bytes {
            Controller::<true>::from_data(Controller(s.clone()), cx)?
        } else {
            Controller::<false>::from_data(Controller(s.clone()), cx)?
        }
        .into();
        s.borrow_mut().controller = controller.clone();
        let value = invoke(start, &this, controller, cx)?;
        watch(&s, JsPromise::resolve(value, cx)?, true, cx)?;
        Ok(Self(s))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        iteration::install(class)?;
        pipe::install(class);
        class.method(
            js_string!("tee"),
            0,
            NativeFunction::from_fn_ptr(tee::split),
        );
        get(
            class,
            "locked",
            NativeFunction::from_copy_closure(|this, _, _| {
                Ok(stream(this)?.borrow().reader.is_some().into())
            }),
        );
        class.method(
            js_string!("getReader"),
            0,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let mode = option(args.get_or_undefined(0), "mode", cx)?;
                if mode.is_undefined() {
                    return Reader::<false>::create(this, cx);
                }
                if mode.to_string(cx)? != js_string!("byob") {
                    return Err(bad().into());
                }
                Reader::<true>::create(this, cx)
            }),
        );
        class.method(
            js_string!("cancel"),
            0,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let out = stream(this).and_then(|s| {
                    if s.borrow().reader.is_some() {
                        return Err(bad().into());
                    }
                    cancel(&s, args.get_or_undefined(0), cx)
                });
                promise(out, cx)
            }),
        );
        Ok(())
    }
}

fn reaction(s: &Shared, start: bool, reject: bool, cx: &Context) -> JsFunction {
    FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            move |_, args, s: &Shared, cx| {
                if reject {
                    fail(s, args.get_or_undefined(0).clone(), cx)?;
                } else {
                    let run = {
                        let mut st = s.borrow_mut();
                        if start {
                            st.started = true;
                            true
                        } else {
                            st.pulling = false;
                            std::mem::take(&mut st.again)
                        }
                    };
                    if run {
                        pull(s, cx)?;
                    }
                }
                Ok(undefined())
            },
            s.clone(),
        ),
    )
    .build()
}
fn watch(s: &Shared, p: JsPromise, start: bool, cx: &mut Context) -> JsResult<()> {
    p.then(
        Some(reaction(s, start, false, cx)),
        Some(reaction(s, start, true, cx)),
        cx,
    )?;
    Ok(())
}
fn pull(s: &Shared, cx: &mut Context) -> JsResult<()> {
    let (func, this, arg) = {
        let mut st = s.borrow_mut();
        if !st.should_pull() {
            return Ok(());
        }
        if st.pulling {
            st.again = true;
            return Ok(());
        }
        if st.blob.is_some() {
            st.pulling = true;
            let stream = s.clone();
            crate::timers::queue_task(cx, move |cx| {
                if let Err(e) = consume(&stream, cx) {
                    fail(&stream, e.into_opaque(cx)?, cx)?;
                }
                Ok(undefined())
            });
            return Ok(());
        }
        if st.pull.is_none() {
            return Ok(());
        }
        st.pulling = true;
        (st.pull.clone(), st.source.clone(), st.controller.clone())
    };
    let result = invoke(func, &this, arg, cx);
    watch(s, as_promise(result, cx)?, false, cx)
}

pub(super) fn from_blob(data: Data, text: bool, cx: &mut Context) -> JsResult<JsValue> {
    let blob = Some(Input {
        data,
        position: 0,
        decoder: text.then(|| encoding_rs::UTF_8.new_decoder_with_bom_removal()),
    });
    let s = Gc::new(GcRefCell::new(State::default()));
    {
        let mut st = s.borrow_mut();
        st.blob = blob;
        st.bytes = !text;
        st.started = true;
    }
    Ok(Stream::from_data(Stream(s), cx)?.into())
}

// BodyStreamBuffer::ProcessData. Hold the immutable slice until the last read,
// and carry partial UTF-8 sequences across tasks like TextDecoderTransformer.
fn consume(s: &Shared, cx: &mut Context) -> JsResult<()> {
    let (last, chunk) = {
        let mut st = s.borrow_mut();
        let st = &mut *st;
        let Some(input) = st.blob.as_mut() else {
            return Ok(());
        };
        let bytes = input.data.bytes();
        let end = (input.position + 65536).min(bytes.len());
        let last = end == bytes.len();
        let part = &bytes[input.position..end];
        input.position = end;
        let chunk = if let Some(decoder) = input.decoder.as_mut() {
            let mut out =
                String::with_capacity(decoder.max_utf8_buffer_length(part.len()).unwrap());
            let (status, read, _) = decoder.decode_to_string(part, &mut out, last);
            debug_assert_eq!(status, encoding_rs::CoderResult::InputEmpty);
            debug_assert_eq!(read, part.len());
            (!out.is_empty()).then(|| JsString::from(out).into())
        } else {
            if !part.is_empty() {
                st.buffers.push_back(View {
                    buf: array_buffer(part, cx)?,
                    start: 0,
                    len: part.len(),
                });
                st.total += part.len() as f64;
            }
            None
        };
        (last, chunk)
    };
    if let Some(value) = chunk {
        enqueue(s, value, cx)?
    }
    if last && s.borrow().open() {
        s.borrow_mut().closing = true;
    }
    drain(s, cx)?;
    s.borrow_mut().pulling = false;
    pull(s, cx)
}

fn done(result: &ReadTarget, value: JsValue, end: bool, cx: &mut Context) -> JsResult<()> {
    let obj = ObjectInitializer::new(cx)
        .property(js_string!("value"), value, Attribute::all())
        .property(js_string!("done"), end, Attribute::all())
        .build();
    // Internal reads are not JS iteration records. Do not let an inherited
    // then accessor observe a chunk in pipeTo or tee.
    if result.internal {
        obj.set_prototype(None);
    }
    result
        .functions
        .resolve
        .call(&undefined(), &[obj.into()], cx)?;
    Ok(())
}
fn fail(s: &Shared, error: JsValue, cx: &mut Context) -> JsResult<()> {
    let (reader, requests) = {
        let mut st = s.borrow_mut();
        if !st.readable() {
            return Ok(());
        }
        st.error = Some(error.clone());
        st.clear();
        st.request = None;
        (st.reader.clone(), std::mem::take(&mut st.pending))
    };
    network::release(s, cx);
    if let Some(slot) = reader {
        let f = slot.borrow().settle.reject.clone();
        f.call(&undefined(), std::slice::from_ref(&error), cx)?;
    }
    for r in requests {
        if let Some(f) = &r.result {
            f.functions
                .reject
                .call(&undefined(), std::slice::from_ref(&error), cx)?;
        }
    }
    Ok(())
}

fn close(s: &Shared, cancelled: bool, cx: &mut Context) -> JsResult<()> {
    let (reader, pending) = {
        let mut st = s.borrow_mut();
        if !st.readable() {
            return Ok(());
        }
        // With a user-provided byte source the source still owns the active
        // BYOB view after close(). It returns the buffer by responding with 0.
        let wait = !cancelled
            && !st.internal
            && st.blob.is_none()
            && st
                .pending
                .front()
                .is_some_and(|r| r.into.as_ref().is_some_and(|v| v.byob));
        st.closed = true;
        st.clear();
        let pending = if wait {
            VecDeque::new()
        } else {
            if cancelled {
                st.request = None;
            }
            let mut pending = std::mem::take(&mut st.pending);
            if !cancelled
                && st.request.is_some()
                && let Some(dest) = pending.front_mut().and_then(|read| read.into.take())
            {
                st.pending.push_back(Pending {
                    result: None,
                    into: Some(dest),
                });
            }
            pending
        };
        (st.reader.clone(), pending)
    };
    network::release(s, cx);
    if let Some(slot) = reader {
        let f = slot.borrow().settle.resolve.clone();
        f.call(&undefined(), &[], cx)?;
    }
    bytes::complete(pending, cancelled, cx)
}
fn cancel(s: &Shared, reason: &JsValue, cx: &mut Context) -> JsResult<JsPromise> {
    s.borrow_mut().disturbed = true;
    let (func, this) = {
        let st = s.borrow();
        if let Some(e) = &st.error {
            return Err(JsError::from_opaque(e.clone()));
        }
        if st.closed {
            return JsPromise::resolve(undefined(), cx);
        }
        (st.cancel.clone(), st.source.clone())
    };
    close(s, true, cx)?;
    let result = invoke(func, &this, reason.clone(), cx);
    let promise = as_promise(result, cx)?;
    let ignore = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(|_, _, _| Ok(undefined())),
    )
    .build();
    promise.then(Some(ignore), None, cx)
}
fn drain(s: &Shared, cx: &mut Context) -> JsResult<()> {
    if s.borrow().bytes {
        return bytes::drain(s, cx);
    }
    while s.borrow().readable() {
        let pair = {
            let mut st = s.borrow_mut();
            if st.queue.is_empty() || st.pending.is_empty() {
                None
            } else {
                let (value, n) = st.queue.pop_front().unwrap();
                st.total = (st.total - n).max(0.);
                let request = st.pending.pop_front().unwrap();
                Some((request, value))
            }
        };
        let closing = {
            let st = s.borrow();
            st.closing && st.queue.is_empty()
        };
        if closing {
            close(s, false, cx)?
        }
        let Some((request, value)) = pair else { break };
        if !closing {
            pull(s, cx)?;
        }
        done(request.result.as_ref().unwrap(), value, false, cx)?;
    }
    Ok(())
}

fn enqueue(s: &Shared, value: JsValue, cx: &mut Context) -> JsResult<()> {
    let pending = s.borrow_mut().pending.pop_front();
    if let Some(read) = pending {
        done(read.result.as_ref().unwrap(), value, false, cx)?;
    } else {
        let size = s.borrow().size.clone();
        let n = if let Some(f) = size {
            let n = f
                .call(&undefined(), std::slice::from_ref(&value), cx)
                .and_then(|v| v.to_number(cx))
                .and_then(|n| {
                    if n.is_finite() && n >= 0. {
                        Ok(n)
                    } else {
                        Err(range().into())
                    }
                });
            match n {
                Ok(n) => n,
                Err(e) => {
                    let error = e.into_opaque(cx)?;
                    fail(s, error.clone(), cx)?;
                    return Err(JsError::from_opaque(error));
                }
            }
        } else {
            1.
        };
        let mut st = s.borrow_mut();
        if st.readable() {
            st.queue.push_back((value, n));
            st.total += n;
        }
    }
    pull(s, cx)
}

impl<const B: bool> Controller<B> {
    fn state(this: &JsValue) -> JsResult<Shared> {
        let obj = this.as_object().ok_or_else(bad)?;
        Ok(obj.downcast_ref::<Self>().ok_or_else(bad)?.0.clone())
    }
}
impl<const B: bool> Class for Controller<B> {
    const NAME: &'static str = if B {
        "ReadableByteStreamController"
    } else {
        "ReadableStreamDefaultController"
    };
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(bad().into())
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "desiredSize",
            NativeFunction::from_copy_closure(|this, _, _| {
                let s = Self::state(this)?;
                let st = s.borrow();
                Ok(if st.closed {
                    0.into()
                } else if st.error.is_some() {
                    JsValue::null()
                } else {
                    (st.high - st.total).into()
                })
            }),
        );
        if B {
            get(
                class,
                "byobRequest",
                NativeFunction::from_copy_closure(|this, _, cx| {
                    bytes::request(&Self::state(this)?, cx)
                }),
            );
        }
        class.method(
            js_string!("close"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| {
                let s = Self::state(this)?;
                if !s.borrow().open() {
                    return Err(bad().into());
                }
                s.borrow_mut().closing = true;
                drain(&s, cx)?;
                Ok(undefined())
            }),
        );
        class.method(
            js_string!("error"),
            0,
            NativeFunction::from_copy_closure(|this, args, cx| {
                fail(&Self::state(this)?, args.get_or_undefined(0).clone(), cx)?;
                Ok(undefined())
            }),
        );
        class.method(
            js_string!("enqueue"),
            usize::from(B),
            NativeFunction::from_copy_closure(|this, args, cx| {
                let s = Self::state(this)?;
                if !s.borrow().open() {
                    return Err(bad().into());
                }
                let value = args.get_or_undefined(0).clone();
                if B {
                    bytes::enqueue(&s, value, cx)?
                } else {
                    enqueue(&s, value, cx)?
                }
                Ok(undefined())
            }),
        );
        Ok(())
    }
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    writable::install(cx)?;
    transform::install(cx)?;
    codec::install(cx)?;
    cx.register_global_class::<Stream>()?;
    cx.register_global_class::<Controller<false>>()?;
    cx.register_global_class::<Controller<true>>()?;
    cx.register_global_class::<Reader<false>>()?;
    cx.register_global_class::<Reader<true>>()?;
    cx.register_global_class::<bytes::Request>()?;
    strategy::install(cx)
}

#[test]
#[ignore = "run upstream/compare-streams.sh with the verified Chromium sources"]
fn blink_decisions() {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(std::env::var_os("BLINK_STREAM_VECTORS").unwrap()).unwrap();
    let mut lines = BufReader::new(file).lines().map(Result::unwrap);
    let mut cx = Context::default();
    let (_, functions) = JsPromise::new_pending(&mut cx);
    let mut st = State::default();
    for _ in 0..1764 {
        let line = lines.next().unwrap();
        let data: Vec<_> = line.split_whitespace().collect();
        let bits = data[1].parse::<usize>().unwrap();
        st.closed = data[0] == "1";
        st.error = (data[0] == "2").then(undefined);
        st.closing = bits & 4 != 0;
        st.started = bits & 8 != 0;
        st.pending.clear();
        if bits & 2 != 0 {
            st.pending.push_back(Pending {
                result: Some(ReadTarget {
                    functions: functions.clone(),
                    internal: false,
                }),
                into: None,
            });
        }
        st.high = data[2].parse().unwrap();
        st.total = data[3].parse().unwrap();
        assert_eq!(st.should_pull(), data[4] == "1", "{line}");
    }
    for _ in 0..100000 {
        let line = lines.next().unwrap();
        let v: Vec<usize> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let (end, ready) = bytes::fill_limit(v[0], v[1], v[2], v[3], v[4]);
        assert_eq!((end - v[2], usize::from(ready)), (v[5], v[6]), "{line}");
    }
    writable::check_vectors(&mut lines);
    assert!(lines.next().is_none());
    eprintln!("102646 matching Blink read, byte-fill, writer and pipe decisions");
}
