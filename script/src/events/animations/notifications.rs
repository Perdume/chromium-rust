// Blink animation.cc: ResetPendingTasks, NotifyReady, AsyncFinishMicrotask,
// CommitFinishNotification and QueueFinishedEvent.
use super::*;
use boa_engine::{
    builtins::promise::ResolvingFunctions, job::PromiseJob, object::builtins::JsPromise,
};

#[derive(Default, Trace, Finalize)]
pub(super) struct State {
    pub pending: bool,
    // CommitPendingPause clears start time only when the pause is ready.
    // An intervening play keeps it visible until the same task resolves.
    pub pause_start: Option<f64>,
    task: Option<crate::timers::Key>,
    ready: Option<JsPromise>,
    ready_callbacks: Option<ResolvingFunctions>,
    queued: bool,
    committed: bool,
}

// A play interrupted by pause (or vice versa) keeps the unresolved promise.
pub(super) fn begin(obj: &JsObject, cx: &mut Context) {
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    let n = &mut e.notifications;
    if e.kind != 0 || n.pending {
        return;
    }
    n.pending = true;
    n.ready = None;
    drop(data);
    schedule_ready(obj, cx);
}

// A detached timeline suspends pending tasks without replacing ready.
pub(super) fn schedule_ready(obj: &JsObject, cx: &mut Context) {
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    let n = &mut e.notifications;
    if !n.pending {
        return;
    }
    if e.null_timeline {
        if let Some(key) = n.task.take() {
            crate::timers::cancel_dom_task(cx, key);
        }
    } else if n.task.is_none() {
        let animation = obj.clone();
        n.task = Some(crate::timers::queue_dom_task(cx, move |cx| {
            complete_ready(&animation, false, cx)?;
            Ok(JsValue::undefined())
        }));
    }
}

pub(super) fn ready(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    let (promise, callbacks) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let n = &mut data.effect.as_mut().unwrap().notifications;
        if let Some(p) = &n.ready {
            return Ok(p.clone().into());
        }
        let (promise, cb) = JsPromise::new_pending(cx);
        promise.mark_handled();
        n.ready = Some(promise.clone());
        n.ready_callbacks = Some(cb);
        (
            promise,
            if n.pending {
                None
            } else {
                n.ready_callbacks.take()
            },
        )
    };
    resolve(obj, callbacks, false, cx)?;
    Ok(promise.into())
}

pub(super) fn complete_ready(obj: &JsObject, cancel: bool, cx: &mut Context) -> JsResult<()> {
    let callbacks = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        let n = &mut e.notifications;
        if !n.pending {
            return Ok(());
        }
        if let Some(rate) = e.pending_rate.take() {
            e.rate = rate;
        }
        n.pause_start = None;
        n.pending = false;
        if let Some(key) = n.task.take() {
            crate::timers::cancel_dom_task(cx, key);
        }
        if cancel {
            n.ready = None;
        }
        n.ready_callbacks.take()
    };
    resolve(obj, callbacks, cancel, cx)
}

// Resolving with an animation can synchronously call a custom "then" getter.
fn resolve(
    obj: &JsObject,
    callbacks: Option<ResolvingFunctions>,
    cancel: bool,
    cx: &mut Context,
) -> JsResult<()> {
    if let Some(cb) = callbacks {
        if cancel {
            let reason = exception::create("AbortError", cx)?.into_opaque(cx)?;
            cb.reject.call(&JsValue::undefined(), &[reason], cx)?;
        } else {
            cb.resolve
                .call(&JsValue::undefined(), &[obj.clone().into()], cx)?;
        }
    }
    Ok(())
}

pub(super) fn settle(obj: &JsObject, cx: &mut Context) -> JsResult<()> {
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    if e.state == "idle" {
        e.notifications.committed = false;
        e.finished = None;
        let cb = e.callbacks.take();
        drop(data);
        complete_ready(obj, true, cx)?;
        return resolve(obj, cb, true, cx);
    }
    if e.state != "finished" {
        e.notifications.committed = false;
        if e.callbacks.is_none() {
            e.finished = None;
        }
        drop(data);
        watch(obj, cx);
        return Ok(());
    }
    if e.notifications.committed {
        let cb = e.callbacks.take();
        drop(data);
        return resolve(obj, cb, false, cx);
    }
    if !e.notifications.queued {
        e.notifications.queued = true;
        let animation = obj.clone();
        cx.enqueue_job(
            PromiseJob::new(move |cx| {
                animation
                    .downcast_mut::<Target>()
                    .unwrap()
                    .effect
                    .as_mut()
                    .unwrap()
                    .notifications
                    .queued = false;
                commit(&animation, cx)?;
                Ok(JsValue::undefined())
            })
            .into(),
        );
    }
    Ok(())
}

pub(super) fn commit(obj: &JsObject, cx: &mut Context) -> JsResult<()> {
    {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if e.state != "finished" || e.notifications.committed || e.null_timeline {
            return Ok(());
        }
    }
    complete_ready(obj, false, cx)?;
    let (callbacks, current) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        // Completing ready may re-enter and move the animation away from its end.
        if e.state != "finished" || e.notifications.committed {
            return Ok(());
        }
        e.notifications.committed = true;
        (e.callbacks.take(), e.current_ms)
    };
    resolve(obj, callbacks, false, cx)?;
    let timeline = crate::timers::frames::timeline_time(cx);
    queue_event(obj, "finish", current, Some(timeline), cx)
}

pub(super) fn queue_event(
    obj: &JsObject,
    name: &'static str,
    current: Option<f64>,
    timeline: Option<f64>,
    cx: &mut Context,
) -> JsResult<()> {
    // A finished promise reaction can install a listener before dispatch.
    // Capture the event timestamps now, but read listeners in the DOM task.
    let target = obj.clone();
    let event = payload::playback_event(name, current, timeline, cx)?;
    crate::timers::queue_dom_task(cx, move |cx| {
        dispatch(&target, &target, &event, true, cx)?;
        Ok(JsValue::undefined())
    });
    Ok(())
}
