// Blink TransformStream and TransformStreamDefaultController. The readable
// and writable sides share the same start promise. A change in demand wakes
// a blocked write, and a full readable queue ends the current pull.
use super::*;
use deferred::{Deferred, observe};
use writable::{Sink, Writable};

type Link = Gc<GcRefCell<Bridge>>;
#[derive(Trace, Finalize)]
struct Bridge {
    input: Option<Sink>,
    output: Option<Shared>,
    transformer: JsValue,
    controller: JsValue,
    transform: Option<JsObject>,
    flush: Option<JsObject>,
    cancel: Option<JsObject>,
    backpressure: bool,
    change: Deferred,
    finish: Option<Deferred>,
}
impl Bridge {
    fn input(&self) -> Sink {
        self.input.as_ref().unwrap().clone()
    }
    fn output(&self) -> Shared {
        self.output.as_ref().unwrap().clone()
    }
    fn clear(&mut self) {
        self.transform = None;
        self.flush = None;
        self.cancel = None;
        self.transformer = undefined();
    }
    fn set_pressure(&mut self, on: bool, cx: &mut Context) -> JsResult<()> {
        if on != self.backpressure {
            self.change.settle(None, cx)?;
            self.change = Deferred::new(cx);
            self.backpressure = on;
        }
        Ok(())
    }
}
#[derive(Trace, Finalize, JsData)]
pub(super) struct Transform {
    pub(super) readable: JsValue,
    pub(super) writable: JsValue,
}
#[derive(Trace, Finalize, JsData)]
struct Control(Link);

fn error_input(t: &Link, reason: JsValue, cx: &mut Context) -> JsResult<()> {
    let input = t.borrow().input();
    t.borrow_mut().clear();
    writable::start_error(&input, reason, cx)?;
    t.borrow_mut().set_pressure(false, cx)
}
fn error(t: &Link, reason: JsValue, cx: &mut Context) -> JsResult<()> {
    let output = t.borrow().output();
    fail(&output, reason.clone(), cx)?;
    error_input(t, reason, cx)
}
fn end_output(t: &Link, cx: &mut Context) -> JsResult<()> {
    let s = t.borrow().output();
    if s.borrow().open() {
        s.borrow_mut().closing = true;
        drain(&s, cx)?;
    }
    Ok(())
}
fn push(t: &Link, value: JsValue, cx: &mut Context) -> JsResult<()> {
    let s = t.borrow().output();
    if !s.borrow().open() {
        return Err(bad().into());
    }
    if let Err(e) = enqueue(&s, value, cx) {
        let reason = e.into_opaque(cx)?;
        error_input(t, reason.clone(), cx)?;
        return Err(JsError::from_opaque(
            s.borrow().error.clone().unwrap_or(reason),
        ));
    }
    if !s.borrow().should_pull() {
        t.borrow_mut().set_pressure(true, cx)?;
    }
    Ok(())
}

fn perform(t: &Link, chunk: JsValue, cx: &mut Context) -> JsResult<JsValue> {
    let (input, func, this, control) = {
        let st = t.borrow();
        (
            st.input(),
            st.transform.clone(),
            st.transformer.clone(),
            st.controller.clone(),
        )
    };
    if let Some(reason) = input.borrow().error.clone() {
        return Err(JsError::from_opaque(reason));
    }
    let output = if let Some(f) = func {
        f.call(&this, &[chunk, control], cx)
    } else {
        push(t, chunk, cx).map(|()| undefined())
    };
    let p = as_promise(output, cx)?;
    let reject = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, t: &Link, cx| {
                let e = args.get_or_undefined(0).clone();
                error(t, e.clone(), cx)?;
                Err(JsError::from_opaque(e))
            },
            t.clone(),
        ),
    )
    .build();
    Ok(p.then(None, Some(reject), cx)?.into())
}
fn write(t: &Link, chunk: JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if !t.borrow().backpressure {
        return perform(t, chunk, cx);
    }
    let wait = t.borrow().change.promise.clone();
    let ready = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, _, (t, chunk): &(Link, JsValue), cx| perform(t, chunk.clone(), cx),
            (t.clone(), chunk),
        ),
    )
    .build();
    Ok(wait.then(Some(ready), None, cx)?.into())
}

#[derive(Copy, Clone, PartialEq)]
enum Finish {
    Close,
    Abort,
    Cancel,
}
fn finish(t: &Link, kind: Finish, reason: JsValue, cx: &mut Context) -> JsResult<JsValue> {
    // Publish before calling the transformer, so a reentrant opposite-side
    // close or cancel joins this same operation.
    let (this, func, arg, done) = {
        let mut st = t.borrow_mut();
        if let Some(p) = &st.finish {
            return Ok(p.promise.clone().into());
        }
        let done = Deferred::new(cx);
        st.finish = Some(done.clone());
        let (func, arg) = if kind == Finish::Close {
            (st.flush.clone(), st.controller.clone())
        } else {
            (st.cancel.clone(), reason.clone())
        };
        let this = st.transformer.clone();
        st.clear();
        (this, func, arg, done)
    };
    let user_cancel = kind == Finish::Cancel && func.is_some();
    let op = as_promise(invoke(func, &this, arg, cx), cx)?;
    let closing = kind == Finish::Close;
    let cancelling = kind == Finish::Cancel;
    observe(
        op,
        (t.clone(), reason, closing, cancelling, user_cancel),
        |(t, reason, closing, cancelling, user_cancel), r, cx| {
            let (input, output, done) = {
                let st = t.borrow();
                (st.input(), st.output(), st.finish.as_ref().unwrap().clone())
            };
            let mut failure = r.err();
            if *cancelling {
                // Without a transformer cancellation callback, cancellation
                // succeeds even when an earlier abort controls writer.closed.
                if *user_cancel && input.borrow().errored && failure.is_none() {
                    failure = input.borrow().error.clone();
                } else {
                    error_input(t, failure.clone().unwrap_or_else(|| reason.clone()), cx)?;
                }
            } else if let Some(e) = output.borrow().error.clone() {
                failure = Some(e);
            } else if *closing && failure.is_none() {
                end_output(t, cx)?;
            } else {
                error(t, failure.clone().unwrap_or_else(|| reason.clone()), cx)?;
            }
            done.settle(failure.as_ref(), cx)
        },
        cx,
    )?;
    Ok(done.promise.clone().into())
}

// Use private dictionaries, including for the strategies, so constructing
// a transform does not invoke any prototype setters or global constructors.
fn algorithms(t: &Link, start: &JsPromise, source: bool, cx: &mut Context) -> JsResult<JsValue> {
    let obj = JsObject::with_null_proto();
    let begin = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, _, p: &JsPromise, _| Ok(p.clone().into()),
            start.clone(),
        ),
    )
    .build();
    obj.create_data_property_or_throw(js_string!("start"), begin, cx)?;
    let names: &[&str] = if source {
        &["pull", "cancel"]
    } else {
        &["write", "close", "abort"]
    };
    for &name in names {
        let f = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure_with_captures(
                move |_, args, t: &Link, cx| {
                    let arg = args.get_or_undefined(0).clone();
                    match name {
                        "pull" => {
                            t.borrow_mut().set_pressure(false, cx)?;
                            Ok(t.borrow().change.promise.clone().into())
                        }
                        "write" => write(t, arg, cx),
                        "close" => finish(t, Finish::Close, arg, cx),
                        "abort" => finish(t, Finish::Abort, arg, cx),
                        _ => finish(t, Finish::Cancel, arg, cx),
                    }
                },
                t.clone(),
            ),
        )
        .build();
        obj.create_data_property_or_throw(JsString::from(name), f, cx)?;
    }
    Ok(obj.into())
}

fn unpack(v: &JsValue, cx: &mut Context) -> JsResult<(JsValue, JsValue)> {
    let obj = object(v, cx)?;
    Ok((
        obj.get(js_string!("size"), cx)?,
        obj.get(js_string!("highWaterMark"), cx)?,
    ))
}
fn strategy((size, hwm): (JsValue, JsValue), default: f64, cx: &mut Context) -> JsResult<JsValue> {
    method(size.clone())?;
    let high = if hwm.is_undefined() {
        default
    } else {
        hwm.to_number(cx)?
    };
    if high < 0. || high.is_nan() {
        return Err(range().into());
    }
    let obj = JsObject::with_null_proto();
    obj.create_data_property_or_throw(js_string!("size"), size, cx)?;
    obj.create_data_property_or_throw(js_string!("highWaterMark"), high, cx)?;
    Ok(obj.into())
}

// Native transforms use private algorithms and default queue sizes. Author
// overrides on the JS prototypes must not intercept these operations.
pub(super) fn native(
    transform: NativeFunction,
    flush: NativeFunction,
    cx: &mut Context,
) -> JsResult<Transform> {
    let obj = JsObject::with_null_proto();
    for (name, algorithm) in [("transform", transform), ("flush", flush)] {
        let f = FunctionObjectBuilder::new(cx.realm(), algorithm).build();
        obj.create_data_property_or_throw(JsString::from(name), f, cx)?;
    }
    let defaults = JsObject::with_null_proto();
    Transform::data_constructor(
        &undefined(),
        &[obj.into(), defaults.clone().into(), defaults.into()],
        cx,
    )
}

pub(super) fn enqueue_native(
    controller: &JsValue,
    value: JsValue,
    cx: &mut Context,
) -> JsResult<()> {
    push(&link(controller)?, value, cx)
}

impl Class for Transform {
    const NAME: &'static str = "TransformStream";
    const ATTRIBUTES: Attribute = GLOBAL;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let obj = object(args.get_or_undefined(0), cx)?;
        let ws = unpack(args.get_or_undefined(1), cx)?;
        let rs = unpack(args.get_or_undefined(2), cx)?;
        if !obj.get(js_string!("writableType"), cx)?.is_undefined() {
            return Err(range().into());
        }
        let ws = strategy(ws, 1., cx)?;
        if !obj.get(js_string!("readableType"), cx)?.is_undefined() {
            return Err(range().into());
        }
        let rs = strategy(rs, 0., cx)?;
        let transform = method(obj.get(js_string!("transform"), cx)?)?;
        let flush = method(obj.get(js_string!("flush"), cx)?)?;
        let cancel = method(obj.get(js_string!("cancel"), cx)?)?;
        let start = method(obj.get(js_string!("start"), cx)?)?;
        let this: JsValue = obj.into();
        let t = Gc::new(GcRefCell::new(Bridge {
            input: None,
            output: None,
            transformer: this.clone(),
            controller: undefined(),
            transform,
            flush,
            cancel,
            backpressure: true,
            change: Deferred::new(cx),
            finish: None,
        }));
        let (first, settle) = JsPromise::new_pending(cx);
        let writable = Writable::data_constructor(
            &undefined(),
            &[algorithms(&t, &first, false, cx)?, ws],
            cx,
        )?;
        let readable =
            Stream::data_constructor(&undefined(), &[algorithms(&t, &first, true, cx)?, rs], cx)?;
        let controller: JsValue = Control::from_data(Control(t.clone()), cx)?.into();
        {
            let mut st = t.borrow_mut();
            st.input = Some(writable.0.clone());
            st.output = Some(readable.0.clone());
            st.controller = controller.clone();
        }
        let result = invoke(start, &this, controller, cx)?;
        settle.resolve.call(&undefined(), &[result], cx)?;
        Ok(Self {
            readable: Stream::from_data(readable, cx)?.into(),
            writable: Writable::from_data(writable, cx)?.into(),
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        for name in ["readable", "writable"] {
            get(
                class,
                name,
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = this.as_object().ok_or_else(bad)?;
                    let ts = obj.downcast_ref::<Self>().ok_or_else(bad)?;
                    Ok(if name == "readable" {
                        ts.readable.clone()
                    } else {
                        ts.writable.clone()
                    })
                }),
            );
        }
        Ok(())
    }
}

fn link(this: &JsValue) -> JsResult<Link> {
    let obj = this.as_object().ok_or_else(bad)?;
    Ok(obj.downcast_ref::<Control>().ok_or_else(bad)?.0.clone())
}
impl Class for Control {
    const NAME: &'static str = "TransformStreamDefaultController";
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
                let output = link(this)?.borrow().output();
                let st = output.borrow();
                Ok(if st.error.is_some() {
                    JsValue::null()
                } else if st.closed {
                    0.into()
                } else {
                    (st.high - st.total).into()
                })
            }),
        );
        for name in ["enqueue", "error", "terminate"] {
            class.method(
                JsString::from(name),
                0,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let t = link(this)?;
                    let value = args.get_or_undefined(0).clone();
                    match name {
                        "enqueue" => push(&t, value, cx)?,
                        "error" => error(&t, value, cx)?,
                        _ => {
                            end_output(&t, cx)?;
                            error_input(
                                &t,
                                JsError::from(
                                    JsNativeError::typ()
                                        .with_message("The transform stream has been terminated"),
                                )
                                .into_opaque(cx)?,
                                cx,
                            )?;
                        }
                    }
                    Ok(undefined())
                }),
            );
        }
        Ok(())
    }
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Transform>()?;
    cx.register_global_class::<Control>()
}
