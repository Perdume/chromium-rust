// Blink TeeEngine / ByteStreamTeeEngine. Both branches share one upstream
// read. The branch with demand drives the next read, even if its peer stalls.
use super::*;
use boa_engine::object::builtins::JsArray;
type Tee = Gc<GcRefCell<Pair>>;
#[derive(Trace, Finalize)]
struct Pair {
    clone_second: bool,
    source: Shared,
    branches: [Shared; 2],
    reasons: [Option<JsValue>; 2],
    reading: bool,
    cancelled: JsPromise,
    settle: ResolvingFunctions,
}
fn settle(pair: &Tee, cx: &mut Context) -> JsResult<()> {
    if pair.borrow().reasons.iter().any(Option::is_none) {
        let f = pair.borrow().settle.resolve.clone();
        f.call(&undefined(), &[], cx)?;
    }
    Ok(())
}
fn error_handler(pair: &Tee, cx: &Context) -> JsFunction {
    FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, pair: &Tee, cx| {
                let branches = pair.borrow().branches.clone();
                for branch in branches {
                    fail(&branch, args.get_or_undefined(0).clone(), cx)?;
                }
                settle(pair, cx)?;
                Ok(undefined())
            },
            pair.clone(),
        ),
    )
    .build()
}
fn abort(pair: &Tee, i: usize, reason: JsValue, cx: &mut Context) -> JsResult<JsValue> {
    let (source, reasons, promise, resolve) = {
        let mut pair = pair.borrow_mut();
        pair.reasons[i] = Some(reason);
        (
            pair.source.clone(),
            pair.reasons.clone(),
            pair.cancelled.clone(),
            pair.settle.resolve.clone(),
        )
    };
    if let [Some(a), Some(b)] = reasons {
        let reason: JsValue = JsArray::from_iter([a, b], cx).into();
        let value = match cancel(&source, &reason, cx) {
            Ok(p) => p,
            Err(e) => JsPromise::reject(e, cx)?,
        };
        resolve.call(&undefined(), &[value.into()], cx)?;
    }
    Ok(promise.into())
}
fn read(pair: &Tee, i: usize, cx: &mut Context) -> JsResult<()> {
    let (source, branch) = {
        let mut pair = pair.borrow_mut();
        if pair.reading {
            return Ok(());
        }
        pair.reading = true;
        (pair.source.clone(), pair.branches[i].clone())
    };
    let dest = if branch.borrow().bytes {
        bytes::tee_view(&branch, cx)?
    } else {
        None
    };
    let p = match reader::read_from(&source, dest.as_ref().map(|v| (v, 1)), true, cx) {
        Ok(p) => p,
        Err(e) => JsPromise::reject(e, cx)?,
    };
    let f = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            |_, args, pair: &Tee, cx| {
                let item = args.get_or_undefined(0);
                let end = option(item, "done", cx)?.to_boolean();
                let value = option(item, "value", cx)?;
                dispatch(pair, value, end, cx)?;
                Ok(undefined())
            },
            pair.clone(),
        ),
    )
    .build();
    p.then(Some(f), Some(error_handler(pair, cx)), cx)?;
    Ok(())
}
fn dispatch(pair: &Tee, value: JsValue, end: bool, cx: &mut Context) -> JsResult<()> {
    let branches = pair.borrow().branches.clone();
    if end {
        for branch in branches {
            if branch.borrow().open() {
                branch.borrow_mut().closing = true;
                if let Err(e) = drain(&branch, cx) {
                    fail(&branch, e.into_opaque(cx)?, cx)?;
                }
            }
        }
        return settle(pair, cx);
    }
    let bytes = branches[0].borrow().bytes;
    let clone_second = pair.borrow().clone_second;
    let other = if clone_second && !bytes && branches[1].borrow().open() {
        match crate::events::messaging::copy_chunk(&value, cx) {
            Ok(copy) => copy,
            Err(e) => {
                let reason = e.into_opaque(cx)?;
                for branch in branches {
                    fail(&branch, reason.clone(), cx)?;
                }
                let source = pair.borrow().source.clone();
                let _ = cancel(&source, &reason, cx);
                return settle(pair, cx);
            }
        }
    } else if bytes && branches[1].borrow().open() {
        let src = View::parse(&value, cx)?;
        let guard = src.buf.data().ok_or_else(bad)?;
        JsUint8Array::from_array_buffer(
            array_buffer(&guard[src.start..src.start + src.len], cx)?,
            cx,
        )?
        .into()
    } else {
        value.clone()
    };
    for (branch, chunk) in branches.iter().zip([value, other]) {
        if branch.borrow().open() {
            if bytes {
                bytes::enqueue(branch, chunk, cx)?
            } else {
                enqueue(branch, chunk, cx)?
            }
        }
    }
    pair.borrow_mut().reading = false;
    for (i, branch) in branches.iter().enumerate() {
        if branch.borrow().should_pull() {
            read(pair, i, cx)?;
            break;
        }
    }
    Ok(())
}
fn algorithm(pair: &Tee, i: usize, is_cancel: bool, cx: &Context) -> JsObject {
    FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure_with_captures(
            move |_, args, pair: &Tee, cx| {
                if is_cancel {
                    return abort(pair, i, args.get_or_undefined(0).clone(), cx);
                }
                read(pair, i, cx)?;
                Ok(undefined())
            },
            pair.clone(),
        ),
    )
    .build()
    .into()
}
pub(super) fn split(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    Ok(JsArray::from_iter(branches(this, false, cx)?, cx).into())
}
pub(super) fn branches(
    this: &JsValue,
    clone_second: bool,
    cx: &mut Context,
) -> JsResult<[JsValue; 2]> {
    let source = stream(this)?;
    let _reader = Reader::<false>::create(this, cx)?;
    let bytes = source.borrow().bytes;
    let (cancelled, settle) = JsPromise::new_pending(cx);
    let branches = [
        Gc::new(GcRefCell::new(State::default())),
        Gc::new(GcRefCell::new(State::default())),
    ];
    let pair = Gc::new(GcRefCell::new(Pair {
        clone_second,
        source: source.clone(),
        branches: branches.clone(),
        reasons: [None, None],
        reading: false,
        cancelled,
        settle,
    }));
    let mut streams = [undefined(), undefined()];
    for (i, branch) in branches.into_iter().enumerate() {
        {
            let mut st = branch.borrow_mut();
            st.bytes = bytes;
            st.internal = true;
            st.high = if bytes { 0. } else { 1. };
            st.pull = Some(algorithm(&pair, i, false, cx));
            st.cancel = Some(algorithm(&pair, i, true, cx));
        }
        network::inherit(&source, &branch, cx)?;
        watch(&branch, JsPromise::resolve(undefined(), cx)?, true, cx)?;
        streams[i] = Stream::from_data(Stream(branch), cx)?.into();
    }
    let closed = source
        .borrow()
        .reader
        .as_ref()
        .unwrap()
        .borrow()
        .closed
        .clone();
    closed.then(None, Some(error_handler(&pair, cx)), cx)?;
    Ok(streams)
}
