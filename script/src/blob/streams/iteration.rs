// ReadableStream::IterationSource. Serialize next/return requests and keep the
// internal reader independent of replaceable properties on its JS prototype.
use super::*;
use boa_engine::{builtins::promise::PromiseState, property::PropertyDescriptor};
type Handle = Gc<GcRefCell<Iteration>>;
#[derive(Trace, Finalize)]
struct Iteration {
    reader: JsValue,
    prevent_cancel: bool,
    finished: bool,
    last: Option<JsPromise>,
}
#[derive(JsData, Trace, Finalize)]
struct Iter(Handle);
fn result(value: JsValue, cx: &mut Context) -> JsValue {
    ObjectInitializer::new(cx)
        .property(js_string!("value"), value, Attribute::all())
        .property(js_string!("done"), true, Attribute::all())
        .build()
        .into()
}
fn release(it: &Handle, cx: &mut Context) -> JsResult<()> {
    let reader = {
        let mut state = it.borrow_mut();
        state.finished = true;
        std::mem::take(&mut state.reader)
    };
    Reader::<false>::release(&reader, cx)?;
    Ok(())
}
fn finish_read(it: &Handle, reject: bool, cx: &Context) -> JsFunction {
    FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            move |_, args, it: &Handle, cx| {
                let item = args.get_or_undefined(0).clone();
                if reject {
                    release(it, cx)?;
                    return Err(JsError::from_opaque(item));
                }
                if option(&item, "done", cx)?.to_boolean() {
                    release(it, cx)?;
                }
                Ok(item)
            },
            it.clone(),
        ),
    )
    .build()
}
fn advance(it: &Handle, stop: Option<JsValue>, cx: &mut Context) -> JsResult<JsPromise> {
    let (reader, prevent, finished) = {
        let st = it.borrow();
        (st.reader.clone(), st.prevent_cancel, st.finished)
    };
    if finished {
        return JsPromise::resolve(result(stop.unwrap_or_default(), cx), cx);
    }
    if let Some(reason) = stop {
        let cancelled = if prevent {
            None
        } else {
            let s = Reader::<false>::owner(&reader)?;
            Some(cancel(&s, &reason, cx))
        };
        release(it, cx)?;
        if let Some(p) = cancelled {
            let ret = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure_with_captures(
                    |_, _, reason: &JsValue, cx| Ok(result(reason.clone(), cx)),
                    reason,
                ),
            )
            .build();
            return p?.then(Some(ret), None, cx);
        }
        return JsPromise::resolve(result(reason, cx), cx);
    }
    let p = match Reader::<false>::read(&reader, &[], cx) {
        Ok(p) => p,
        Err(e) => {
            release(it, cx)?;
            return Err(e);
        }
    };
    p.then(
        Some(finish_read(it, false, cx)),
        Some(finish_read(it, true, cx)),
        cx,
    )
}
fn next(this: &JsValue, stop: Option<JsValue>, cx: &mut Context) -> JsResult<JsPromise> {
    let obj = this.as_object().ok_or_else(bad)?;
    let it = obj.downcast_ref::<Iter>().ok_or_else(bad)?.0.clone();
    let last = it.borrow().last.clone();
    let value = if let Some(p) = last
        && matches!(p.state(), PromiseState::Pending)
    {
        let after = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure_with_captures(
                |_, _, (it, stop): &(Handle, Option<JsValue>), cx| {
                    Ok(advance(it, stop.clone(), cx)?.into())
                },
                (it.clone(), stop),
            ),
        )
        .build();
        p.then(Some(after.clone()), Some(after), cx)?
    } else {
        advance(&it, stop, cx)?
    };
    it.borrow_mut().last = Some(value.clone());
    Ok(value)
}
pub(super) fn install(class: &mut ClassBuilder<'_>) -> JsResult<()> {
    let cx = class.context();
    let proto = JsObject::from_proto_and_data(
        cx.intrinsics()
            .objects()
            .iterator_prototypes()
            .async_iterator(),
        boa_engine::builtins::object::OrdinaryObject,
    );
    for name in ["next", "return"] {
        let stop = name == "return";
        let f = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                promise(
                    next(this, stop.then(|| args.get_or_undefined(0).clone()), cx),
                    cx,
                )
            }),
        )
        .name(JsString::from(name))
        .length(usize::from(stop))
        .build();
        proto.define_property_or_throw(
            JsString::from(name),
            PropertyDescriptor::builder()
                .value(f)
                .writable(true)
                .configurable(true)
                .enumerable(true),
            cx,
        )?;
    }
    let f = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |this, args, proto: &JsObject, cx| {
                let prevent_cancel =
                    option(args.get_or_undefined(0), "preventCancel", cx)?.to_boolean();
                let reader = Reader::<false>::create(this, cx)?;
                let it = Iteration {
                    reader,
                    prevent_cancel,
                    finished: false,
                    last: None,
                };
                Ok(
                    JsObject::from_proto_and_data(proto.clone(), Iter(Gc::new(GcRefCell::new(it))))
                        .into(),
                )
            },
            proto,
        ),
    )
    .name(js_string!("values"))
    .build();
    class.property(js_string!("values"), f.clone(), Attribute::all());
    class.property(JsSymbol::async_iterator(), f, GLOBAL);
    Ok(())
}
