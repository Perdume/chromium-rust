// Blink core/streams/writable_stream*.cc. The stream owns the operation
// queue, so releasing a writer never discards writes already submitted.
use super::*;
use crate::events::abort;
use deferred::{Deferred, observe};

pub(super) type Sink = Gc<GcRefCell<Output>>;
pub(super) type Handle = Gc<GcRefCell<WriterLock>>;

#[derive(Trace, Finalize, JsData)]
pub(super) struct Writable(pub Sink);
#[derive(Trace, Finalize, JsData)]
struct Control(Sink);
#[derive(Trace, Finalize, JsData)]
struct Writer(Handle);
#[derive(Trace, Finalize)]
pub(super) struct WriterLock {
    owner: Option<Sink>,
    pub ready: Deferred,
    pub closed: Deferred,
}

#[derive(Trace, Finalize)]
struct Entry {
    chunk: JsValue,
    size: f64,
    done: Deferred,
}
#[derive(Trace, Finalize)]
struct AbortRequest {
    already_erroring: bool,
    done: Deferred,
}

#[derive(Trace, Finalize)]
pub(super) struct Output {
    pub closed: bool,
    pub errored: bool,
    pub error: Option<JsValue>,
    pub writer: Option<Handle>,
    started: bool,
    busy: bool,
    pub close: Option<Deferred>,
    abort: Option<AbortRequest>,
    queue: VecDeque<Entry>,
    total: f64,
    high: f64,
    sink: JsValue,
    controller: JsValue,
    signal: JsObject,
    write_fn: Option<JsObject>,
    close_fn: Option<JsObject>,
    abort_fn: Option<JsObject>,
    size: Option<JsObject>,
}

impl Output {
    pub fn desired(&self) -> Option<f64> {
        if self.error.is_some() {
            None
        } else if self.closed {
            Some(0.)
        } else {
            Some(self.high - self.total)
        }
    }
    pub fn writable(&self) -> bool {
        self.error.is_none() && !self.closed
    }
    fn terminal(&self) -> bool {
        self.closed || self.errored
    }
    fn pressure(&self) -> bool {
        self.high - self.total <= 0.
    }
    fn clear(&mut self) {
        self.write_fn = None;
        self.close_fn = None;
        self.abort_fn = None;
        self.size = None;
        self.sink = undefined();
    }
}
pub(super) fn sink(this: &JsValue) -> JsResult<Sink> {
    let obj = this.as_object().ok_or_else(bad)?;
    Ok(obj.downcast_ref::<Writable>().ok_or_else(bad)?.0.clone())
}

pub(super) fn acquire(s: &Sink, cx: &mut Context) -> JsResult<Handle> {
    let mut st = s.borrow_mut();
    if st.writer.is_some() {
        return Err(bad().into());
    }
    let ready = Deferred::handled(cx);
    let closed = Deferred::handled(cx);
    if let Some(e) = &st.error {
        ready.settle(Some(e), cx)?;
        if st.errored {
            closed.settle(Some(e), cx)?;
        }
    } else {
        if st.closed || st.close.is_some() || !st.pressure() {
            ready.settle(None, cx)?;
        }
        if st.closed {
            closed.settle(None, cx)?;
        }
    }
    let slot = Gc::new(GcRefCell::new(WriterLock {
        owner: Some(s.clone()),
        ready,
        closed,
    }));
    st.writer = Some(slot.clone());
    Ok(slot)
}

pub(super) fn release(slot: &Handle, cx: &mut Context) -> JsResult<()> {
    let mut lock = slot.borrow_mut();
    if let Some(s) = lock.owner.take() {
        s.borrow_mut().writer = None;
        let why = JsError::from(bad()).into_opaque(cx)?;
        lock.ready.ensure_rejected(&why, cx)?;
        lock.closed.ensure_rejected(&why, cx)?;
    }
    Ok(())
}

fn update_pressure(st: &Output, was: bool, cx: &mut Context) -> JsResult<()> {
    if let Some(slot) = &st.writer
        && st.close.is_none()
        && st.writable()
        && was != st.pressure()
    {
        if was {
            slot.borrow().ready.settle(None, cx)?;
        } else {
            slot.borrow_mut().ready = Deferred::handled(cx);
        }
    }
    Ok(())
}

fn reject_closed(s: &Sink, cx: &mut Context) -> JsResult<()> {
    let mut st = s.borrow_mut();
    let close = st.close.take();
    if let Some(p) = close {
        p.settle(st.error.as_ref(), cx)?;
    }
    if let Some(slot) = &st.writer {
        slot.borrow().closed.settle(st.error.as_ref(), cx)?;
    }
    Ok(())
}

fn finish_error(s: &Sink, cx: &mut Context) -> JsResult<()> {
    let (abort, callback, this, reason) = {
        let mut st = s.borrow_mut();
        st.errored = true;
        let reason = st.error.clone().unwrap();
        for item in st.queue.drain(..) {
            item.done.settle(Some(&reason), cx)?;
        }
        st.total = 0.;
        let result = (
            st.abort.take(),
            st.abort_fn.clone(),
            st.sink.clone(),
            reason,
        );
        st.clear();
        result
    };
    if let Some(request) = abort {
        if request.already_erroring {
            request.done.settle(Some(&reason), cx)?;
        } else {
            let p = as_promise(invoke(callback, &this, reason, cx), cx)?;
            return observe(
                p,
                (s.clone(), request.done.clone()),
                |(s, done), r, cx| {
                    done.settle(r.err().as_ref(), cx)?;
                    reject_closed(s, cx)
                },
                cx,
            );
        }
    }
    reject_closed(s, cx)
}

pub(super) fn start_error(s: &Sink, reason: JsValue, cx: &mut Context) -> JsResult<()> {
    {
        let mut st = s.borrow_mut();
        if !st.writable() {
            return Ok(());
        }
        if let Some(writer) = &st.writer {
            writer.borrow_mut().ready.ensure_rejected(&reason, cx)?;
        }
        st.error = Some(reason);
    }
    advance(s, cx)
}

pub(super) fn abort_stream(s: &Sink, reason: JsValue, cx: &mut Context) -> JsResult<JsPromise> {
    if s.borrow().terminal() {
        return JsPromise::resolve(undefined(), cx);
    }
    let signal = s.borrow().signal.clone();
    // Signal handlers can re-enter abort or close before a request is created.
    abort::signal_abort(&signal, &reason, cx)?;
    let done = {
        let mut st = s.borrow_mut();
        if st.terminal() {
            return JsPromise::resolve(undefined(), cx);
        }
        if let Some(r) = &st.abort {
            return Ok(r.done.promise.clone());
        }
        let done = Deferred::new(cx);
        st.abort = Some(AbortRequest {
            already_erroring: st.error.is_some(),
            done: done.clone(),
        });
        done
    };
    start_error(s, reason, cx)?;
    Ok(done.promise.clone())
}

pub(super) fn finish(s: &Sink, cx: &mut Context) -> JsResult<JsPromise> {
    let request = {
        let mut st = s.borrow_mut();
        if st.terminal() || st.close.is_some() {
            return Err(bad().into());
        }
        let p = Deferred::new(cx);
        st.close = Some(p.clone());
        if st.writable()
            && st.pressure()
            && let Some(writer) = &st.writer
        {
            writer.borrow().ready.settle(None, cx)?;
        }
        p
    };
    advance(s, cx)?;
    Ok(request.promise.clone())
}

fn owner(writer: &Handle) -> JsResult<Sink> {
    Ok(writer.borrow().owner.clone().ok_or_else(bad)?)
}
pub(super) fn write(writer: &Handle, chunk: JsValue, cx: &mut Context) -> JsResult<JsPromise> {
    let s = owner(writer)?;
    let size = s.borrow().size.clone();
    let size = match size {
        None => 1.,
        Some(f) => match f
            .call(&undefined(), std::slice::from_ref(&chunk), cx)
            .and_then(|v| v.to_number(cx))
        {
            Ok(n) => n,
            Err(e) => {
                start_error(&s, e.into_opaque(cx)?, cx)?;
                1.
            }
        },
    };
    // The size algorithm may release this lock and acquire another one.
    owner(writer)?;
    let done = Deferred::new(cx);
    {
        let mut st = s.borrow_mut();
        if st.errored {
            return Err(JsError::from_opaque(st.error.clone().unwrap()));
        }
        if st.close.is_some() || st.closed {
            return Err(bad().into());
        }
        if let Some(e) = &st.error {
            return Err(JsError::from_opaque(e.clone()));
        }
        let was = st.pressure();
        st.queue.push_back(Entry {
            chunk,
            size,
            done: done.clone(),
        });
        if size.is_finite() && size >= 0. {
            st.total += size;
            update_pressure(&st, was, cx)?;
        }
    }
    if size < 0. || !size.is_finite() {
        start_error(&s, JsError::from(range()).into_opaque(cx)?, cx)?;
    } else {
        advance(&s, cx)?;
    }
    Ok(done.promise.clone())
}

fn advance(s: &Sink, cx: &mut Context) -> JsResult<()> {
    let (func, this, args) = {
        let mut st = s.borrow_mut();
        if !st.started || st.busy || st.terminal() {
            return Ok(());
        }
        if st.error.is_some() {
            drop(st);
            return finish_error(s, cx);
        }
        let action = if let Some(first) = st.queue.front() {
            (
                st.write_fn.clone(),
                st.sink.clone(),
                vec![first.chunk.clone(), st.controller.clone()],
            )
        } else if st.close.is_some() {
            (st.close_fn.clone(), st.sink.clone(), vec![])
        } else {
            return Ok(());
        };
        st.busy = true;
        action
    };
    let output = if let Some(f) = func {
        f.call(&this, &args, cx)
    } else {
        Ok(undefined())
    };
    let p = as_promise(output, cx)?;
    if args.is_empty() {
        s.borrow_mut().clear();
        observe(p, s.clone(), close_complete, cx)
    } else {
        observe(p, s.clone(), write_complete, cx)
    }
}

fn failed(s: &Sink, reason: JsValue, cx: &mut Context) -> JsResult<()> {
    if s.borrow().writable() {
        start_error(s, reason, cx)
    } else {
        advance(s, cx)
    }
}
fn write_complete(s: &Sink, r: Result<JsValue, JsValue>, cx: &mut Context) -> JsResult<()> {
    {
        let mut st = s.borrow_mut();
        st.busy = false;
        let entry = st.queue.pop_front().unwrap();
        entry.done.settle(r.as_ref().err(), cx)?;
        if r.is_ok() {
            let was = st.pressure();
            st.total = (st.total - entry.size).max(0.);
            update_pressure(&st, was, cx)?;
        }
    }
    match r {
        Ok(_) => advance(s, cx),
        Err(e) => failed(s, e, cx),
    }
}
fn close_complete(s: &Sink, r: Result<JsValue, JsValue>, cx: &mut Context) -> JsResult<()> {
    {
        let mut st = s.borrow_mut();
        st.busy = false;
        st.close.take().unwrap().settle(r.as_ref().err(), cx)?;
        if let Some(request) = st.abort.take() {
            request.done.settle(r.as_ref().err(), cx)?;
        }
        if r.is_ok() {
            st.closed = true;
            st.error = None;
            if let Some(slot) = &st.writer {
                slot.borrow().closed.settle(None, cx)?;
            }
        }
    }
    match r {
        Ok(_) => Ok(()),
        Err(e) => failed(s, e, cx),
    }
}

impl Class for Writable {
    const NAME: &'static str = "WritableStream";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let sink = object(args.get_or_undefined(0), cx)?;
        let strategy = object(args.get_or_undefined(1), cx)?;
        let size = strategy.get(js_string!("size"), cx)?;
        let high = strategy.get(js_string!("highWaterMark"), cx)?;
        if !sink.get(js_string!("type"), cx)?.is_undefined() {
            return Err(range().into());
        }
        let size = method(size)?;
        let high = if high.is_undefined() {
            1.
        } else {
            high.to_number(cx)?
        };
        if high.is_nan() || high < 0. {
            return Err(range().into());
        }
        let write_fn = method(sink.get(js_string!("write"), cx)?)?;
        let close_fn = method(sink.get(js_string!("close"), cx)?)?;
        let abort_fn = method(sink.get(js_string!("abort"), cx)?)?;
        let start = method(sink.get(js_string!("start"), cx)?)?;
        let this: JsValue = sink.into();
        let s = Gc::new(GcRefCell::new(Output {
            sink: this.clone(),
            controller: undefined(),
            signal: abort::new_signal(undefined(), cx)?,
            write_fn,
            close_fn,
            abort_fn,
            size,
            high,
            total: 0.,
            queue: VecDeque::new(),
            writer: None,
            started: false,
            busy: false,
            closed: false,
            errored: false,
            error: None,
            close: None,
            abort: None,
        }));
        let controller: JsValue = Control::from_data(Control(s.clone()), cx)?.into();
        s.borrow_mut().controller = controller.clone();
        let value = invoke(start, &this, controller, cx)?;
        observe(
            JsPromise::resolve(value, cx)?,
            s.clone(),
            |s, r, cx| {
                s.borrow_mut().started = true;
                match r {
                    Ok(_) => advance(s, cx),
                    Err(e) => failed(s, e, cx),
                }
            },
            cx,
        )?;
        Ok(Self(s))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "locked",
            NativeFunction::from_copy_closure(|this, _, _| {
                Ok(sink(this)?.borrow().writer.is_some().into())
            }),
        );
        class.method(
            js_string!("getWriter"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| {
                Ok(Writer::from_data(Writer(acquire(&sink(this)?, cx)?), cx)?.into())
            }),
        );
        for name in ["close", "abort"] {
            class.method(
                JsString::from(name),
                0,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let out = sink(this).and_then(|s| {
                        if s.borrow().writer.is_some() {
                            return Err(bad().into());
                        }
                        if name == "close" {
                            finish(&s, cx)
                        } else {
                            abort_stream(&s, args.get_or_undefined(0).clone(), cx)
                        }
                    });
                    promise(out, cx)
                }),
            );
        }
        Ok(())
    }
}
fn handle(this: &JsValue) -> JsResult<Handle> {
    let obj = this.as_object().ok_or_else(bad)?;
    Ok(obj.downcast_ref::<Writer>().ok_or_else(bad)?.0.clone())
}

impl Class for Writer {
    const NAME: &'static str = "WritableStreamDefaultWriter";
    const ATTRIBUTES: Attribute = GLOBAL;
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Ok(Self(acquire(&sink(args.get_or_undefined(0))?, cx)?))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "desiredSize",
            NativeFunction::from_copy_closure(|this, _, _| {
                Ok(owner(&handle(this)?)?
                    .borrow()
                    .desired()
                    .map_or_else(JsValue::null, JsValue::from))
            }),
        );
        for name in ["ready", "closed"] {
            get(
                class,
                name,
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    promise(
                        handle(this).map(|slot| {
                            let lock = slot.borrow();
                            if name == "ready" {
                                lock.ready.promise.clone()
                            } else {
                                lock.closed.promise.clone()
                            }
                        }),
                        cx,
                    )
                }),
            );
        }
        for name in ["close", "abort", "write"] {
            class.method(
                JsString::from(name),
                usize::from(name == "write"),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let out = handle(this).and_then(|slot| match name {
                        "close" => finish(&owner(&slot)?, cx),
                        "abort" => {
                            abort_stream(&owner(&slot)?, args.get_or_undefined(0).clone(), cx)
                        }
                        _ => write(&slot, args.get_or_undefined(0).clone(), cx),
                    });
                    promise(out, cx)
                }),
            );
        }
        class.method(
            js_string!("releaseLock"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| {
                release(&handle(this)?, cx)?;
                Ok(undefined())
            }),
        );
        Ok(())
    }
}
fn control(this: &JsValue) -> JsResult<Sink> {
    let obj = this.as_object().ok_or_else(bad)?;
    Ok(obj.downcast_ref::<Control>().ok_or_else(bad)?.0.clone())
}
impl Class for Control {
    const NAME: &'static str = "WritableStreamDefaultController";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(bad().into())
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "signal",
            NativeFunction::from_copy_closure(|this, _, _| {
                Ok(control(this)?.borrow().signal.clone().into())
            }),
        );
        class.method(
            js_string!("error"),
            0,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let s = control(this)?;
                if s.borrow().writable() {
                    s.borrow_mut().clear();
                    start_error(&s, args.get_or_undefined(0).clone(), cx)?;
                }
                Ok(undefined())
            }),
        );
        Ok(())
    }
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Writable>()?;
    cx.register_global_class::<Writer>()?;
    cx.register_global_class::<Control>()
}

#[cfg(test)]
pub(super) fn check_vectors(lines: &mut impl Iterator<Item = String>) {
    let mut page = crate::Realm::new(&serde_json::json!({"nodes":[],"selectors":{}})).unwrap();
    let cx = &mut page.cx;
    let sink = Writable::data_constructor(&undefined(), &[], cx).unwrap();
    let mut st = sink.0.borrow_mut();
    let mut src = State::default();
    for _ in 0..882 {
        let line = lines.next().unwrap();
        let data: Vec<_> = line.split_whitespace().collect();
        src.closed = data[0] == "1";
        src.error = (data[0] == "2").then(undefined);
        st.closed = data[1] == "1";
        st.errored = data[1] == "3";
        st.error = matches!(data[1], "2" | "3").then(undefined);
        st.close = (data[2] == "1").then(|| Deferred::new(cx));
        st.high = data[3].parse().unwrap();
        st.total = data[4].parse().unwrap();
        assert_eq!(st.pressure(), data[5] == "1", "{line}");
        if data[6] == "null" {
            assert!(st.desired().is_none(), "{line}");
        } else {
            let actual = st.desired().unwrap();
            let expected = data[6].parse::<f64>().unwrap();
            assert!(
                actual == expected || actual.is_nan() && expected.is_nan(),
                "{line}"
            );
        }
        pipe::check_decision(&src, &st, cx, data[7], data[8] == "1");
    }
}
