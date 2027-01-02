// Copyright 2015 The Chromium Authors. See upstream/CHROMIUM-LICENSE.
// Blink FrameRequestCallbackCollection (web-exposed callbacks), the
// ScriptedAnimationController and PageAnimator timestamp handoff.
mod animation_clock;
use super::{Coordinator, elapsed};
use boa_engine::{
    Context, JsNativeError, JsResult, JsValue, NativeFunction, js_string,
    object::{FunctionObjectBuilder, JsObject, ObjectInitializer},
    property::Attribute,
};
use std::collections::VecDeque;

// viz::BeginFrameArgs::DefaultInterval(), measured in integer microseconds.
// No vsync source is available through our X11 image upload path.
const INTERVAL: u64 = 1_000_000 / 60;

struct Callback {
    id: i32,
    function: JsObject,
    legacy: bool,
}

#[derive(Default)]
pub(super) struct Frames {
    pending: VecDeque<Callback>,
    running: VecDeque<Callback>,
    last_id: i32,
    pub deadline: Option<u64>,
    hidden: bool,
    update: bool,
    animation_clock: animation_clock::AnimationClock,
}

impl Frames {
    fn get(cx: &mut Context) -> &mut Self {
        &mut Coordinator::get(cx).frames
    }

    fn reschedule(&mut self, now: u64) {
        if self.hidden || (!self.update && self.pending.is_empty()) {
            self.deadline = None;
        } else if self.deadline.is_none() {
            self.deadline = Some((now / INTERVAL + 1) * INTERVAL);
        }
    }

    fn request(&mut self, now: u64, function: JsObject, legacy: bool) -> i32 {
        self.last_id = self.last_id.wrapping_add(1);
        let id = self.last_id;
        self.pending.push_back(Callback {
            id,
            function,
            legacy,
        });
        self.reschedule(now);
        id
    }

    fn cancel(&mut self, id: i32) {
        for list in [&mut self.pending, &mut self.running] {
            if let Some(index) = list.iter().position(|item| item.id == id) {
                list.remove(index);
                break;
            }
        }
        if !self.update && self.pending.is_empty() {
            self.deadline = None;
        }
    }
}

fn request(args: &[JsValue], cx: &mut Context, legacy: bool) -> JsResult<JsValue> {
    let function = args
        .first()
        .and_then(JsValue::as_callable)
        .ok_or_else(|| JsNativeError::typ().with_message("Expected a frame callback"))?;
    let now = elapsed(cx);
    Ok(Frames::get(cx).request(now, function, legacy).into())
}

fn cancel(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let arg = args
        .first()
        .ok_or_else(|| JsNativeError::typ().with_message("Missing animation frame ID"))?;
    let id = crate::numbers::double_to_i32(arg.to_number(cx)?);
    Frames::get(cx).cancel(id);
    Ok(JsValue::undefined())
}

pub fn request_update(cx: &mut Context) {
    let now = elapsed(cx);
    let frames = Frames::get(cx);
    frames.update = true;
    frames.reschedule(now);
}

pub fn set_visible(cx: &mut Context, visible: bool) -> bool {
    let now = elapsed(cx);
    let frames = Frames::get(cx);
    let hidden = !visible;
    if frames.hidden == hidden {
        return false;
    }
    frames.hidden = hidden;
    frames.reschedule(now);
    true
}

pub(super) fn service(cx: &mut Context, now: u64) -> JsResult<()> {
    // Missed presentation opportunities are skipped. Every callback in a
    // single update receives the same document timeline timestamp.
    execute_frame(cx, now - now % INTERVAL)
}

fn execute_frame(cx: &mut Context, frame_us: u64) -> JsResult<()> {
    let state = Coordinator::get(cx);
    let frame_us = state.frames.animation_clock.update(frame_us);
    let timestamp = state.clamper.milliseconds(frame_us);
    let legacy = state.wall_origin_ms as f64 + timestamp;
    let frames = &mut state.frames;
    frames.deadline = None;
    frames.update = false;
    crate::media::notify(cx)?;
    // Requests made by resize and media listeners join this frame.
    let frames = Frames::get(cx);
    frames.deadline = None;
    debug_assert!(frames.running.is_empty());
    std::mem::swap(&mut frames.pending, &mut frames.running);
    // Keep both lists accessible to cancelAnimationFrame during callback
    // execution and the intervening microtask checkpoints.
    while let Some(callback) = Frames::get(cx).running.pop_front() {
        let arg = if callback.legacy { legacy } else { timestamp };
        if let Err(e) = callback
            .function
            .call(&JsValue::undefined(), &[arg.into()], cx)
        {
            crate::report_exception(e, cx);
        }
        crate::events::rejections::microtask_checkpoint(cx)?;
    }
    Ok(())
}

pub(crate) fn task_start(cx: &mut Context) {
    Frames::get(cx).animation_clock.task_start();
}

pub(crate) fn timeline_time(cx: &mut Context) -> f64 {
    let now = elapsed(cx);
    let state = Coordinator::get(cx);
    let us = state.frames.animation_clock.current(now, true);
    state.clamper.milliseconds(us)
}

pub fn timeline(cx: &mut Context) -> JsObject {
    let getter = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|_, _, cx| Ok(timeline_time(cx).into())),
    )
    .name(js_string!("get currentTime"))
    .build();
    ObjectInitializer::new(cx)
        .accessor(
            js_string!("currentTime"),
            Some(getter),
            None,
            Attribute::ENUMERABLE,
        )
        .build()
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_builtin_callable(
        js_string!("requestAnimationFrame"),
        1,
        NativeFunction::from_fn_ptr(|_, a, c| request(a, c, false)),
    )?;
    cx.register_global_builtin_callable(
        js_string!("webkitRequestAnimationFrame"),
        1,
        NativeFunction::from_fn_ptr(|_, a, c| request(a, c, true)),
    )?;
    for key in [
        js_string!("cancelAnimationFrame"),
        js_string!("webkitCancelAnimationFrame"),
    ] {
        cx.register_global_builtin_callable(key, 1, NativeFunction::from_fn_ptr(cancel))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use boa_engine::Source;

    // Blink ScriptedAnimationControllerTest.CoarsenedFrameTimestamps. Use
    // its zero frame and exact five-frame sequence with sub-100us jitter.
    #[test]
    fn coarsened_frame_timestamps() {
        let mut cx = crate::timers::context(true).unwrap();
        let origin = Coordinator::get(&mut cx).wall_origin_ms as f64;
        let mut previous = (0., 0.);
        for frame in 0..5 {
            cx.eval(Source::from_bytes(
                "var standard, legacy;
              requestAnimationFrame(t => standard=t);
              webkitRequestAnimationFrame(t => legacy=t);",
            ))
            .unwrap();
            let time = if frame == 0 {
                0
            } else {
                1_000_000 + 16_000 * frame + 13 * frame + 7
            };
            execute_frame(&mut cx, time).unwrap();
            let standard = cx
                .eval(Source::from_bytes("standard"))
                .unwrap()
                .as_number()
                .unwrap();
            let legacy = cx
                .eval(Source::from_bytes("legacy"))
                .unwrap()
                .as_number()
                .unwrap();
            assert!(standard >= 0. && legacy >= origin);
            assert!((legacy - origin - standard).abs() < 0.001);
            if frame > 0 {
                let a = standard - previous.0;
                let b = legacy - previous.1;
                assert!((a - b).abs() < 0.001);
                let us = (a * 1000.).round() as i64;
                assert_eq!(us, (b * 1000.).round() as i64);
                assert_eq!(us % 100, 0);
            }
            previous = (standard, legacy);
        }
    }
}
