use super::*;
pub(super) type Slot = Gc<GcRefCell<Lock>>;
#[derive(Trace, Finalize)]
pub(super) struct Lock {
    owner: Option<Shared>,
    pub(super) closed: JsPromise,
    pub(super) settle: ResolvingFunctions,
}
#[derive(JsData, Trace, Finalize)]
pub(super) struct Reader<const BYOB: bool>(Slot);
impl<const B: bool> Reader<B> {
    fn acquire(value: &JsValue, cx: &mut Context) -> JsResult<Self> {
        let s = stream(value)?;
        let mut st = s.borrow_mut();
        if st.reader.is_some() || B && !st.bytes {
            return Err(bad().into());
        }
        let (closed, settle) = JsPromise::new_pending(cx);
        closed.mark_handled();
        if st.closed {
            settle.resolve.call(&undefined(), &[], cx)?;
        }
        if let Some(e) = &st.error {
            settle
                .reject
                .call(&undefined(), std::slice::from_ref(e), cx)?;
        }
        let slot = Gc::new(GcRefCell::new(Lock {
            owner: Some(s.clone()),
            closed,
            settle,
        }));
        st.reader = Some(slot.clone());
        Ok(Self(slot))
    }
    pub(super) fn create(value: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
        Ok(Self::from_data(Self::acquire(value, cx)?, cx)?.into())
    }
    fn slot(this: &JsValue) -> JsResult<Slot> {
        let obj = this.as_object().ok_or_else(bad)?;
        Ok(obj.downcast_ref::<Self>().ok_or_else(bad)?.0.clone())
    }
    pub(super) fn owner(this: &JsValue) -> JsResult<Shared> {
        Ok(Self::slot(this)?.borrow().owner.clone().ok_or_else(bad)?)
    }
    pub(super) fn release(this: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
        let slot = Self::slot(this)?;
        let Some(s) = slot.borrow_mut().owner.take() else {
            return Ok(undefined());
        };
        let error = JsError::from(bad()).into_opaque(cx)?;
        let (readable, requests) = {
            let mut st = s.borrow_mut();
            st.reader = None;
            let mut requests = std::mem::take(&mut st.pending);
            // Preserve the first pull-into descriptor for an outstanding
            // source BYOB request, even after this reader loses its lock.
            if let Some(first) = requests.front_mut()
                && st.blob.is_none()
                && let Some(view) = first.into.take()
            {
                st.pending.push_back(Pending {
                    into: Some(view),
                    result: None,
                });
            }
            (st.readable(), requests)
        };
        if readable {
            let reject = slot.borrow().settle.reject.clone();
            reject.call(&undefined(), std::slice::from_ref(&error), cx)?;
        } else {
            let p = JsPromise::reject(JsError::from_opaque(error.clone()), cx)?;
            p.mark_handled();
            slot.borrow_mut().closed = p;
        }
        for request in requests {
            if let Some(f) = &request.result {
                f.functions
                    .reject
                    .call(&undefined(), std::slice::from_ref(&error), cx)?;
            }
        }
        Ok(undefined())
    }
    pub(super) fn read(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsPromise> {
        let min = if B {
            let m = option(args.get_or_undefined(1), "min", cx)?;
            if m.is_undefined() {
                1
            } else {
                bytes::unsigned(&m, cx)?
            }
        } else {
            1
        };
        let s = Self::owner(this)?;
        read_from(
            &s,
            if B {
                Some((args.get_or_undefined(0), min))
            } else {
                None
            },
            false,
            cx,
        )
    }
}
pub(super) fn read_from(
    s: &Shared,
    byob: Option<(&JsValue, usize)>,
    internal: bool,
    cx: &mut Context,
) -> JsResult<JsPromise> {
    let (closed, error, auto) = {
        let st = s.borrow();
        (st.closed, st.error.clone(), st.auto)
    };
    let into = if let Some((value, min)) = byob {
        Some(IntoBuffer::read(value, min, error.is_none(), cx)?)
    } else if !closed
        && error.is_none()
        && s.borrow().buffers.is_empty()
        && let Some(n) = auto
    {
        Some(IntoBuffer::auto(n, cx)?)
    } else {
        None
    };
    s.borrow_mut().disturbed = true;
    if let Some(error) = error {
        return Err(JsError::from_opaque(error));
    }
    let (p, functions) = JsPromise::new_pending(cx);
    let result = ReadTarget {
        functions,
        internal,
    };
    if closed {
        let value = match into {
            Some(view) => view.output(cx)?,
            None => undefined(),
        };
        done(&result, value, true, cx)?;
    } else {
        s.borrow_mut().pending.push_back(Pending {
            result: Some(result),
            into,
        });
        let queued = !s.borrow().queue.is_empty();
        if let Err(error) = drain(s, cx) {
            // A partial BYOB element at EOF errors the stream. fail() has
            // already rejected this read. Returning a second promise would
            // leave the original rejected promise without a handler.
            if matches!(
                p.state(),
                boa_engine::builtins::promise::PromiseState::Rejected(_)
            ) {
                return Ok(p);
            }
            return Err(error);
        }
        if !queued {
            pull(s, cx)?;
        }
    }
    Ok(p)
}
impl<const B: bool> Class for Reader<B> {
    const NAME: &'static str = if B {
        "ReadableStreamBYOBReader"
    } else {
        "ReadableStreamDefaultReader"
    };
    const ATTRIBUTES: Attribute = GLOBAL;
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Self::acquire(args.get_or_undefined(0), cx)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        tag(class, Self::NAME);
        get(
            class,
            "closed",
            NativeFunction::from_copy_closure(|this, _, cx| {
                promise(Self::slot(this).map(|s| s.borrow().closed.clone()), cx)
            }),
        );
        class.method(
            js_string!("releaseLock"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| Self::release(this, cx)),
        );
        class.method(
            js_string!("read"),
            usize::from(B),
            NativeFunction::from_copy_closure(|this, args, cx| {
                promise(Self::read(this, args, cx), cx)
            }),
        );
        class.method(
            js_string!("cancel"),
            0,
            NativeFunction::from_copy_closure(|this, args, cx| {
                promise(
                    Self::owner(this).and_then(|s| cancel(&s, args.get_or_undefined(0), cx)),
                    cx,
                )
            }),
        );
        Ok(())
    }
}
