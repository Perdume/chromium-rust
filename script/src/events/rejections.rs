// Blink bindings/core/v8/rejected_promises.cc. See upstream/NOTICES.
use super::*;
use boa_engine::{
    builtins::promise::{OperationType, Promise, PromiseState},
    context::HostHooks,
    object::builtins::{JsPromise, WeakJsPromise},
    vm::SourcePath,
};
use std::collections::VecDeque;

const LIMIT: usize = 1000;

#[derive(Default)]
pub(super) struct Tracker {
    pending: Vec<JsPromise>,
    reported: VecDeque<WeakJsPromise>,
}

pub(crate) struct Hooks;

impl HostHooks for Hooks {
    fn promise_rejection_tracker(
        &self,
        object: &JsObject<Promise>,
        operation: OperationType,
        cx: &mut Context,
    ) {
        if cx.get_data::<Tracker>().is_none() {
            return;
        }
        let promise = JsPromise::from(object.clone());
        match operation {
            OperationType::Reject => {
                // Rejection jobs can run after the initiating frame unwinds.
                let muted = cx.stack_trace().next().is_some_and(|f| {
                    matches!(
                        f.code_block().path(),
                        SourcePath::Script { muted: true, .. }
                    )
                });
                if muted || promise.muted_origin() {
                    return;
                }
                if let PromiseState::Rejected(value) = promise.state()
                    && matches!(
                        JsError::from_opaque(value).source_position(),
                        Some((SourcePath::Script { muted: true, .. }, _))
                    )
                {
                    return;
                }
                tracker(cx).pending.push(promise);
            }
            OperationType::Handle => {
                // Until a report finishes, the engine's handled flag is enough.
                let reported = &mut tracker(cx).reported;
                if let Some(i) = reported
                    .iter()
                    .position(|weak| weak.upgrade().is_some_and(|p| *p == *promise))
                {
                    reported.remove(i);
                    crate::timers::queue_dom_task(cx, move |cx| {
                        deliver("rejectionhandled", &promise, cx)?;
                        Ok(JsValue::undefined())
                    });
                }
            }
        }
    }
}

fn tracker(cx: &mut Context) -> &mut Tracker {
    cx.host_defined_mut().get_mut::<Tracker>().unwrap()
}

fn deliver(name: &str, p: &JsPromise, cx: &mut Context) -> JsResult<()> {
    if let PromiseState::Rejected(reason) = p.state() {
        let window = cx.global_object();
        let event = payload::rejection(name, p.clone(), reason, cx)?;
        dispatch(&window, &window, &event, true, cx)?;
    }
    Ok(())
}

pub(crate) fn microtask_checkpoint(cx: &mut Context) -> JsResult<()> {
    cx.run_jobs()?;
    let Some(state) = cx.host_defined_mut().get_mut::<Tracker>() else {
        return Ok(());
    };
    let mut pending = std::mem::take(&mut state.pending);
    pending.retain(|p| !p.is_handled());
    if !pending.is_empty() {
        crate::timers::queue_dom_task(cx, move |cx| {
            tracker(cx).reported.retain(|weak| weak.upgrade().is_some());
            for p in &pending {
                if p.is_handled() {
                    continue;
                }
                deliver("unhandledrejection", p, cx)?;
                // A handler can be attached during the event itself.
                if !p.is_handled() {
                    let reported = &mut tracker(cx).reported;
                    reported.push_back(p.downgrade());
                    if reported.len() > LIMIT {
                        reported.drain(..LIMIT / 10);
                    }
                }
            }
            Ok(JsValue::undefined())
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use boa_engine::Source;
    use serde_json::json;

    #[test]
    fn reported_promises_are_weak_and_bounded() {
        let mut page =
            crate::Realm::new(&json!({"virtualTime":true,"nodes":[{"tagName":"BODY"}]})).unwrap();
        let cx = &mut page.cx;
        cx.eval(Source::from_bytes(
            "let refs=Array.from({length:1001},(_,i)=>Promise.reject(i));",
        ))
        .unwrap();
        microtask_checkpoint(cx).unwrap();
        boa_gc::force_collect();
        crate::timers::pump(cx, 0).unwrap();
        assert_eq!(tracker(cx).reported.len(), 901);
        cx.eval(Source::from_bytes("refs=null;")).unwrap();
        boa_gc::force_collect();
        assert!(
            tracker(cx)
                .reported
                .iter()
                .all(|weak| weak.upgrade().is_none())
        );
    }
}
