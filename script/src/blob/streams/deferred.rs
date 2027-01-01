use super::*;
use boa_engine::builtins::promise::PromiseState;

// A pending operation and its Web IDL promise. The ready and closed attributes
// can replace an already settled promise when the writer lock is released.
#[derive(Clone, Trace, Finalize)]
pub(super) struct Deferred {
    pub promise: JsPromise,
    functions: ResolvingFunctions,
}

impl Deferred {
    pub fn new(cx: &mut Context) -> Self {
        let (promise, functions) = JsPromise::new_pending(cx);
        Self { promise, functions }
    }
    // Streams marks the implicit writer.closed and writer.ready as handled.
    pub fn handled(cx: &mut Context) -> Self {
        let value = Self::new(cx);
        value.promise.mark_handled();
        value
    }
    pub fn settle(&self, error: Option<&JsValue>, cx: &mut Context) -> JsResult<()> {
        if let Some(error) = error {
            self.functions
                .reject
                .call(&undefined(), std::slice::from_ref(error), cx)?;
        } else {
            self.functions.resolve.call(&undefined(), &[], cx)?;
        }
        Ok(())
    }
    pub fn ensure_rejected(&mut self, reason: &JsValue, cx: &mut Context) -> JsResult<()> {
        if !matches!(self.promise.state(), PromiseState::Pending) {
            *self = Self::handled(cx)
        }
        self.settle(Some(reason), cx)
    }
}

// Use the intrinsic promise operations, bypassing author-defined then methods.
pub(super) fn observe<T: Trace + 'static>(
    promise: JsPromise,
    capture: T,
    callback: fn(&T, Result<JsValue, JsValue>, &mut Context) -> JsResult<()>,
    cx: &mut Context,
) -> JsResult<()> {
    let state = Gc::new(capture);
    let reaction = |failed: bool| {
        FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure_with_captures(
                move |_, args, t: &Gc<T>, cx| {
                    let v = args.get_or_undefined(0).clone();
                    callback(t, if failed { Err(v) } else { Ok(v) }, cx)?;
                    Ok(undefined())
                },
                state.clone(),
            ),
        )
        .build()
    };
    promise.then(Some(reaction(false)), Some(reaction(true)), cx)?;
    Ok(())
}
