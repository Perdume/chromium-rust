// Blink PipeToEngine. Only one read is pending at a time. Writes may queue up
// to the destination's high water mark before we wait for writer.ready.
use super::*;
use crate::events::abort;
use deferred::{Deferred, observe};
use writable::{Handle, Sink};

type Pipe = Gc<GcRefCell<Engine>>;
#[derive(Trace, Finalize)]
struct Options {
    prevent_abort: bool,
    prevent_cancel: bool,
    prevent_close: bool,
    signal: Option<JsObject>,
}
impl Options {
    fn parse(v: &JsValue, cx: &mut Context) -> JsResult<Self> {
        Ok(Self {
            prevent_abort: option(v, "preventAbort", cx)?.to_boolean(),
            prevent_cancel: option(v, "preventCancel", cx)?.to_boolean(),
            prevent_close: option(v, "preventClose", cx)?.to_boolean(),
            signal: abort::check(option(v, "signal", cx)?)?,
        })
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Stop {
    Eof,
    InputError,
    OutputError,
    Abort,
}

#[derive(Trace, Finalize)]
struct Engine {
    input: Shared,
    output: Sink,
    reader: JsValue,
    writer: Handle,
    opts: Options,
    result: Deferred,
    reading: bool,
    last_write: Option<JsPromise>,
    #[unsafe_ignore_trace]
    stopping: Option<Stop>,
    reason: Option<JsValue>,
    hook: Option<JsObject>,
    actions: usize,
    finished: bool,
}

// Error priority and close priority are order-sensitive in CheckInitialState.
fn initial_state(
    src: &State,
    out: &writable::Output,
    cx: &mut Context,
) -> JsResult<Option<(Stop, Option<JsValue>)>> {
    Ok(if src.error.is_some() {
        Some((Stop::InputError, src.error.clone()))
    } else if out.errored {
        Some((Stop::OutputError, out.error.clone()))
    } else if src.closed {
        Some((Stop::Eof, None))
    } else if out.closed || out.close.is_some() {
        Some((
            Stop::OutputError,
            Some(JsError::from(bad()).into_opaque(cx)?),
        ))
    } else {
        None
    })
}

fn wait_for_writes(out: &writable::Output) -> bool {
    out.writable() && out.close.is_none()
}

fn start(source: &JsValue, dest: Sink, opts: Options, cx: &mut Context) -> JsResult<JsPromise> {
    let input = stream(source)?;
    if input.borrow().reader.is_some() || dest.borrow().writer.is_some() {
        return Err(bad().into());
    }
    let reader = Reader::<false>::create(source, cx)?;
    let writer = writable::acquire(&dest, cx)?;
    input.borrow_mut().disturbed = true;
    let result = Deferred::new(cx);
    let promise = result.promise.clone();
    let signal = opts.signal.clone();
    let pipe = Gc::new(GcRefCell::new(Engine {
        input: input.clone(),
        output: dest.clone(),
        reader,
        writer: writer.clone(),
        opts,
        result,
        reading: false,
        last_write: None,
        stopping: None,
        reason: None,
        hook: None,
        actions: 0,
        finished: false,
    }));
    if let Some(signal) = signal {
        let hook: JsObject = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure_with_captures(
                |_, args, p: &Pipe, cx| {
                    shutdown(p, Stop::Abort, Some(args.get_or_undefined(0).clone()), cx)?;
                    Ok(undefined())
                },
                pipe.clone(),
            ),
        )
        .build()
        .into();
        if let Some(reason) = abort::add_algorithm(&signal, hook.clone()) {
            shutdown(&pipe, Stop::Abort, Some(reason), cx)?;
            return Ok(promise);
        }
        pipe.borrow_mut().hook = Some(hook);
    }
    let initial = initial_state(&input.borrow(), &dest.borrow(), cx)?;
    if let Some((action, reason)) = initial {
        shutdown(&pipe, action, reason, cx)?;
    } else {
        let closed = input
            .borrow()
            .reader
            .as_ref()
            .unwrap()
            .borrow()
            .closed
            .clone();
        observe(
            closed,
            pipe.clone(),
            |p, r, cx| match r {
                Err(e) => shutdown(p, Stop::InputError, Some(e), cx),
                Ok(_) if !p.borrow().reading => shutdown(p, Stop::Eof, None, cx),
                _ => Ok(()),
            },
            cx,
        )?;
        let closed = writer.borrow().closed.promise.clone();
        observe(closed, pipe.clone(), write_result, cx)?;
        pump(&pipe, cx)?;
    }
    Ok(promise)
}

fn write_result(p: &Pipe, r: Result<JsValue, JsValue>, cx: &mut Context) -> JsResult<()> {
    if let Err(e) = r {
        shutdown(p, Stop::OutputError, Some(e), cx)?;
    }
    Ok(())
}

fn pump(p: &Pipe, cx: &mut Context) -> JsResult<()> {
    let (input, writer, desired) = {
        let st = p.borrow();
        if st.stopping.is_some() {
            return Ok(());
        }
        let desired = st.output.borrow().desired();
        (st.input.clone(), st.writer.clone(), desired)
    };
    let Some(desired) = desired else {
        return Ok(());
    };
    if desired <= 0. {
        let ready = writer.borrow().ready.promise.clone();
        return observe(
            ready,
            p.clone(),
            |p, r, cx| match r {
                Ok(_) => pump(p, cx),
                Err(e) => shutdown(p, Stop::OutputError, Some(e), cx),
            },
            cx,
        );
    }
    p.borrow_mut().reading = true;
    let read = match reader::read_from(&input, None, true, cx) {
        Ok(r) => r,
        Err(e) => return shutdown(p, Stop::InputError, Some(e.into_opaque(cx)?), cx),
    };
    observe(
        read,
        p.clone(),
        |p, r, cx| {
            p.borrow_mut().reading = false;
            if p.borrow().stopping.is_some() {
                return Ok(());
            }
            let item = match r {
                Ok(v) => v,
                Err(e) => return shutdown(p, Stop::InputError, Some(e), cx),
            };
            if option(&item, "done", cx)?.to_boolean() {
                return shutdown(p, Stop::Eof, None, cx);
            }
            let writer = p.borrow().writer.clone();
            let value = option(&item, "value", cx)?;
            let written = match writable::write(&writer, value, cx) {
                Ok(w) => w,
                Err(e) => return shutdown(p, Stop::OutputError, Some(e.into_opaque(cx)?), cx),
            };
            p.borrow_mut().last_write = Some(written.clone());
            observe(written, p.clone(), write_result, cx)?;
            pump(p, cx)
        },
        cx,
    )
}

fn shutdown(p: &Pipe, stop: Stop, reason: Option<JsValue>, cx: &mut Context) -> JsResult<()> {
    let (wait, last) = {
        let mut st = p.borrow_mut();
        if st.stopping.is_some() {
            return Ok(());
        }
        st.stopping = Some(stop);
        st.reason = reason;
        let wait = {
            let out = st.output.borrow();
            wait_for_writes(&out)
        };
        (wait, st.last_write.take())
    };
    if wait {
        let last = match last {
            Some(w) => w,
            None => JsPromise::resolve(undefined(), cx)?,
        };
        observe(last, p.clone(), |p, _, cx| actions(p, cx), cx)
    } else {
        actions(p, cx)
    }
}
fn actions(p: &Pipe, cx: &mut Context) -> JsResult<()> {
    let (input, output, stop, reason, abort, cancel_input, close) = {
        let st = p.borrow();
        (
            st.input.clone(),
            st.output.clone(),
            st.stopping.unwrap(),
            st.reason.clone().unwrap_or_default(),
            !st.opts.prevent_abort,
            !st.opts.prevent_cancel,
            !st.opts.prevent_close,
        )
    };
    let mut tasks = Vec::new();
    if stop == Stop::Eof && close {
        let (closing, error) = {
            let o = output.borrow();
            (o.closed || o.close.is_some(), o.error.clone())
        };
        if !closing {
            tasks.push(if let Some(e) = error {
                Err(JsError::from_opaque(e))
            } else {
                writable::finish(&output, cx)
            });
        }
    }
    if abort && (stop == Stop::InputError || stop == Stop::Abort && output.borrow().writable()) {
        tasks.push(writable::abort_stream(&output, reason.clone(), cx));
    }
    if cancel_input
        && (stop == Stop::OutputError || stop == Stop::Abort && input.borrow().readable())
    {
        tasks.push(cancel(&input, &reason, cx));
    }
    if tasks.is_empty() {
        return finalize(p, None, cx);
    }
    p.borrow_mut().actions = tasks.len();
    for task in tasks {
        let promise = match task {
            Ok(p) => p,
            Err(e) => JsPromise::reject(e, cx)?,
        };
        observe(
            promise,
            p.clone(),
            |p, r, cx| {
                p.borrow_mut().actions -= 1;
                if r.is_err() || p.borrow().actions == 0 {
                    finalize(p, r.err(), cx)?;
                }
                Ok(())
            },
            cx,
        )?;
    }
    Ok(())
}
fn finalize(p: &Pipe, error: Option<JsValue>, cx: &mut Context) -> JsResult<()> {
    let (reader, writer, reason, result) = {
        let mut st = p.borrow_mut();
        if st.finished {
            return Ok(());
        }
        st.finished = true;
        if let Some(h) = st.hook.take() {
            abort::remove_algorithm(st.opts.signal.as_ref().unwrap(), &h);
        }
        (
            st.reader.clone(),
            st.writer.clone(),
            error.or_else(|| st.reason.take()),
            st.result.clone(),
        )
    };
    writable::release(&writer, cx)?;
    Reader::<false>::release(&reader, cx)?;
    result.settle(reason.as_ref(), cx)
}
pub(super) fn through(source: &JsValue, target: &JsValue, cx: &mut Context) -> JsResult<()> {
    start(
        source,
        writable::sink(target)?,
        Options::parse(&undefined(), cx)?,
        cx,
    )?;
    Ok(())
}

pub(super) fn install(class: &mut ClassBuilder<'_>) {
    class.method(
        js_string!("pipeTo"),
        1,
        NativeFunction::from_copy_closure(|this, args, cx| {
            let out = writable::sink(args.get_or_undefined(0)).and_then(|dest| {
                start(
                    this,
                    dest,
                    Options::parse(args.get_or_undefined(1), cx)?,
                    cx,
                )
            });
            promise(out, cx)
        }),
    );
    class.method(
        js_string!("pipeThrough"),
        1,
        NativeFunction::from_copy_closure(|this, args, cx| {
            let pair = args.get_or_undefined(0);
            let readable = option(pair, "readable", cx)?;
            stream(&readable)?;
            let dest = writable::sink(&option(pair, "writable", cx)?)?;
            start(
                this,
                dest,
                Options::parse(args.get_or_undefined(1), cx)?,
                cx,
            )?
            .mark_handled();
            Ok(readable)
        }),
    );
}

#[cfg(test)]
pub(super) fn check_decision(
    src: &State,
    out: &writable::Output,
    cx: &mut Context,
    action: &str,
    wait: bool,
) {
    let decision = match initial_state(src, out, cx).unwrap() {
        None => "pump",
        Some((Stop::InputError, _)) => "input",
        Some((Stop::OutputError, _)) if out.errored => "output",
        Some((Stop::Eof, _)) => "end",
        Some((Stop::OutputError, _)) => "closed",
        _ => unreachable!(),
    };
    assert_eq!(decision, action);
    assert_eq!(wait_for_writes(out), wait);
}
