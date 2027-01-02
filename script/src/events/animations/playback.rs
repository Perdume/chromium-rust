// Document-timeline playback for script effects and unit-rate CSS effects.
// Blink animation.cc: SetCurrentTimeInternal, CalculateCurrentTime,
// CalculateStartTime, pause, PlayInternal and finish.
use super::*;
use serde_json::{Value, json};

fn millis(row: &Value) -> Option<f64> {
    row.as_f64().map(|s| (s * 1_000_000.).round() / 1000.)
}
pub(super) fn refresh(item: &JsObject, row: &Value, result: &Value) {
    let mut value = item.downcast_mut::<Target>().unwrap();
    let info = value.effect.as_mut().unwrap();
    if info.kind != 0 && row[6].is_array() {
        info.timing = timing::Timing::from_layout(&row[6]);
        if let Some(key) = &info.keyframes {
            key.downcast_mut::<keyframes::Effect>().unwrap().timing = info.timing.clone();
        }
    }
    info.id = row[3].as_u64();
    let time = millis(&row[4]);
    if info.state != "finished" || info.current_ms != time || row[2] != "finished" {
        info.timeline_ms = result["timelineMs"].as_f64().unwrap_or_default();
    }
    info.current_ms = time;
    info.end_ms = millis(&row[5]);
    if let Some(state) = row[2].as_str() {
        info.state = state.into();
    }
}

pub(super) use notifications::settle;

fn finished(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    sync(obj, None, cx)?;
    let (promise, done, model) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        if let Some(p) = &e.finished {
            return Ok(p.clone().into());
        }
        let (p, cb) = boa_engine::object::builtins::JsPromise::new_pending(cx);
        // Blink Animation::finished suppresses unhandledrejection on cancel.
        // Explicit rejection handlers must still receive AbortError.
        p.mark_handled();
        e.finished = Some(p.clone());
        e.callbacks = Some(cb);
        (p, e.state == "finished", e.script_clock)
    };
    if done {
        settle(obj, cx)?;
    } else if model {
        track(obj, cx);
    }
    Ok(promise.into())
}

pub(super) fn track(obj: &JsObject, cx: &mut Context) {
    if cx.get_data::<Pending>().is_none() {
        cx.insert_data(Pending::default());
    }
    let queue = cx.host_defined_mut().get_mut::<Pending>().unwrap();
    if !queue.0.contains(obj) {
        queue.0.push(obj.clone())
    }
}

fn receiver(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| {
            o.downcast_ref::<Target>()
                .is_some_and(|v| v.effect.is_some())
        })
        .ok_or_else(|| invalid("Expected Animation"))
}

pub(super) fn timeline(cx: &mut Context) -> JsResult<JsValue> {
    cx.global_object()
        .get(js_string!("document"), cx)?
        .as_object()
        .ok_or_else(|| invalid("No document"))?
        .get(js_string!("timeline"), cx)
}

pub(in crate::events) fn now(cx: &Context) -> f64 {
    // Match the timestamp precision exposed by the document and frame callbacks.
    crate::timers::timestamp(cx)
}

// Effects with no properties or a script-controlled rate use the document
// clock. Retain explicit seeks outside the interval until play rewinds.
fn sample_model(e: &mut Info, cx: &Context) {
    if e.state != "running" {
        return;
    }
    let now = now(cx);
    let rate = e.effective_rate();
    let mut time = e.current_ms.unwrap_or_default() + (now - e.timeline_ms) * rate;
    if rate > 0. && e.end_ms.is_some_and(|end| time >= end) {
        time = e.end_ms.unwrap().max(e.current_ms.unwrap_or_default());
        e.state = js_string!("finished");
    } else if rate < 0. && time <= 0. {
        time = 0f64.min(e.current_ms.unwrap_or_default());
        e.state = js_string!("finished");
    }
    e.current_ms = Some(time);
    e.timeline_ms = now;
}

pub(super) fn sync(obj: &JsObject, cmd: Option<Value>, cx: &mut Context) -> JsResult<bool> {
    {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        if e.null_timeline {
            return Ok(false);
        }
        if e.script_clock {
            if e.state == "idle" {
                return Ok(false);
            }
            sample_model(e, cx);
            drop(data);
            settle(obj, cx)?;
            return Ok(true);
        }
    }
    let (owner, kind, id, name) = {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if !e.pseudo.is_empty() || e.state == "idle" {
            return Ok(false);
        }
        (e.owner.clone(), e.kind, e.id, e.name.clone())
    };
    let Some(owner) = owner else { return Ok(false) };
    let snapshot = dom::fonts::effect_query(&owner, cmd, cx)?;
    let row = snapshot["effects"].as_array().and_then(|entries| {
        entries.iter().find(|row| {
            row[0].as_bool() == Some(kind == 2)
                && row[1].as_str().is_some_and(|s| name == s)
                && id.is_none_or(|id| row[3].as_u64() == Some(id))
        })
    });
    if let Some(row) = row {
        refresh(obj, row, &snapshot);
        settle(obj, cx)?;
        return Ok(true);
    }
    Ok(false)
}

fn start_time(e: &Info) -> Option<f64> {
    if e.null_timeline {
        return e.detached_start;
    }
    if e.notifications.pending {
        return e.notifications.pause_start;
    }
    if e.state == "idle" || e.state == "paused" || e.rate == 0. {
        return None;
    }
    Some(((e.timeline_ms - e.current_ms? / e.rate) * 1000.).round() / 1000.)
}

fn read(this: &JsValue, start: bool, cx: &mut Context) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    sync(&obj, None, cx)?;
    let data = obj.downcast_ref::<Target>().unwrap();
    let e = data.effect.as_ref().unwrap();
    let time = if start {
        start_time(e)
    } else {
        e.current_ms.filter(|_| e.state != "idle")
    };
    Ok(time.map_or_else(JsValue::null, JsValue::from))
}

// Animation::setStartTime(null) holds the old current time, if resolved.
// Unlike pause(), it completes any pending task without scheduling a new one.
fn clear_start(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    sync(obj, None, cx)?;
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    if e.kind != 0 {
        drop(data);
        return update(&obj.clone().into(), "pause", None, cx);
    }
    take_clock(e, cx);
    e.detached_start = None;
    e.state = if e.current_ms.is_some() {
        js_string!("paused")
    } else {
        js_string!("idle")
    };
    drop(data);
    notifications::complete_ready(obj, false, cx)?;
    sync(obj, None, cx)?;
    Ok(JsValue::undefined())
}

// Renderer rules without forwards fill may have already been removed.
// Use a new identity so their queued events cannot affect a replay.
fn renew_program(e: &mut Info) -> Option<JsObject> {
    let mut owner = None;
    if let (Some((css, declaration)), Some(node)) = (&mut e.program, &e.owner) {
        let old = e.name.to_std_string_lossy();
        let new = create::next_name();
        retire(node, &e.name);
        *css = css.replacen(&old, &new, 1);
        *declaration = declaration.replacen(&old, &new, 1);
        e.name = new.as_str().into();
        owner = Some(node.clone());
    }
    e.id = None;
    owner
}

// Once the script clock owns playback, the renderer only interpolates
// the selected frame. A fresh name isolates queued CSS events.
fn take_clock(e: &mut Info, cx: &Context) {
    if !e.script_clock {
        renew_program(e);
        e.script_clock = true;
        e.timeline_ms = now(cx);
    }
}

// Blink Animation::setPlaybackRate and updatePlaybackRate. A pending
// change is observable through playbackRate only after NotifyReady.
fn change_rate(
    this: &JsValue,
    args: &[JsValue],
    seamless: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    let rate = args.get_or_undefined(0).to_number(cx)?;
    if !rate.is_finite() {
        return Err(invalid("Invalid playback rate"));
    }
    sync(&obj, None, cx)?;
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    if e.kind != 0 {
        if rate == 1. && !seamless {
            return Ok(JsValue::undefined());
        }
        return Err(exception::create("NotSupportedError", cx)?);
    }
    if rate != 1. || e.pending_rate.is_some() {
        take_clock(e, cx);
    }
    let defer =
        seamless && (e.notifications.pending || (e.state == "running" && e.current_ms.is_some()));
    if defer {
        e.pending_rate = Some(rate);
    } else {
        e.pending_rate = None;
        e.rate = rate;
        if e.script_clock && e.state == "finished" {
            e.state = js_string!("running");
            e.timeline_ms = now(cx);
        }
    }
    drop(data);
    if defer {
        notifications::begin(&obj, cx);
    }
    sync(&obj, None, cx)?;
    Ok(JsValue::undefined())
}

fn play_position(time: f64, end: Option<f64>, rate: f64, cx: &mut Context) -> JsResult<f64> {
    if rate < 0. && (time <= 0. || end.is_some_and(|end| time > end)) {
        return end.ok_or(exception::create("InvalidStateError", cx)?);
    }
    if rate > 0. && (time < 0. || end.is_some_and(|end| time >= end)) {
        return Ok(0.);
    }
    Ok(time)
}

// Blink Animation::ReverseInternal. Validate auto-rewind before changing
// the pending rate so a failed reverse preserves the prior play task.
fn reverse(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    sync(obj, None, cx)?;
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    if e.null_timeline {
        return Err(exception::create("InvalidStateError", cx)?);
    }
    if e.kind != 0 {
        return Err(exception::create("NotSupportedError", cx)?);
    }
    let rate = -e.effective_rate();
    let time = play_position(e.current_ms.unwrap_or_default(), e.end_ms, rate, cx)?;
    take_clock(e, cx);
    e.pending_rate = Some(if rate == 0. { 0. } else { rate });
    e.state = js_string!("running");
    e.current_ms = Some(time);
    e.timeline_ms = now(cx);
    drop(data);
    notifications::begin(obj, cx);
    sync(obj, None, cx)?;
    Ok(JsValue::undefined())
}

// Blink Animation::setTimeline. A paused effect retains its hold time.
// An active start time can exist without a timeline, but currentTime
// remains unresolved until the document timeline is attached again.
fn set_timeline(obj: &JsObject, value: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    let detached = value.is_null_or_undefined();
    if !detached && *value != timeline(cx)? {
        return Err(invalid("Expected document timeline"));
    }
    {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if e.null_timeline == detached {
            return Ok(JsValue::undefined());
        }
        if e.kind != 0 {
            return Err(exception::create("NotSupportedError", cx)?);
        }
    }
    sync(obj, None, cx)?;
    let mut data = obj.downcast_mut::<Target>().unwrap();
    let e = data.effect.as_mut().unwrap();
    if detached
        && (e.state == "running" || e.state == "finished")
        && !e.notifications.pending
        && e.rate != 0.
    {
        e.detached_start = e
            .current_ms
            .take()
            .map(|time| e.timeline_ms - time / e.rate);
        e.state = js_string!("running");
    }
    take_clock(e, cx);
    e.null_timeline = detached;
    e.timeline_ms = now(cx);
    if !detached && let Some(start) = e.detached_start.take() {
        e.current_ms = Some((e.timeline_ms - start) * e.rate);
    }
    drop(data);
    notifications::schedule_ready(obj, cx);
    if detached {
        settle(obj, cx)?;
    } else {
        sync(obj, None, cx)?;
    }
    Ok(JsValue::undefined())
}

// Blink Animation::cancel resets time but retains the effect for a new play
// or seek. Drop the old renderer identity before re-entering the host.
fn cancel(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    let (owner, timeline) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        if e.state == "idle" {
            return Ok(JsValue::undefined());
        }
        if e.kind != 0 {
            return Err(exception::create("NotSupportedError", cx)?);
        }
        let owner = renew_program(e);
        e.current_ms = None;
        e.detached_start = None;
        e.state = js_string!("idle");
        e.finished = None;
        (
            owner,
            (!e.null_timeline).then(|| crate::timers::frames::timeline_time(cx)),
        )
    };
    settle(obj, cx)?;
    if let Some(node) = owner {
        dom::fonts::effect_query(&node, None, cx)?;
    }
    notifications::queue_event(obj, "cancel", None, timeline, cx)?;
    Ok(JsValue::undefined())
}

// Animation::overallProgress includes delays and all iterations.
fn overall_progress(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    sync(obj, None, cx)?;
    let data = obj.downcast_ref::<Target>().unwrap();
    let e = data.effect.as_ref().unwrap();
    let attached = e.kind != 0 || e.keyframes.is_some();
    let current = e.current_ms.filter(|_| e.state != "idle");
    Ok(overall::progress(attached, current, e.end_ms).map_or_else(JsValue::null, JsValue::from))
}

fn update(
    this: &JsValue,
    cmd: &str,
    value: Option<&JsValue>,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    if cmd == "reverse" {
        return reverse(&obj, cx);
    }
    if cmd == "cancel" {
        return cancel(&obj, cx);
    }
    let mut position = None;
    if let Some(v) = value {
        if cmd == "startTime" && v.is_null_or_undefined() {
            return clear_start(&obj, cx);
        }
        if v.is_null_or_undefined() {
            if read(this, false, cx)?.is_null() {
                return Ok(JsValue::undefined());
            }
            return Err(invalid("Cannot unset a resolved animation time"));
        }
        let n = numeric::milliseconds(v, cx)?;
        if !n.is_finite() || n.abs() > 9.22e15 {
            return Err(invalid("Invalid animation time"));
        }
        position = Some(n);
    }
    let (seek_from_idle, prepare) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        let idle = e.state == "idle" && e.kind == 0;
        let prepare = e.kind == 0
            && ((cmd == "play" && e.state != "running") || (cmd == "pause" && e.state != "paused"));
        let initial = if idle && matches!(cmd, "pause" | "play") && e.effective_rate() < 0. {
            e.end_ms
                .ok_or(exception::create("InvalidStateError", cx)?)?
        } else {
            0.
        };
        if e.null_timeline {
            match cmd {
                "startTime" | "currentTime" => {
                    let start = cmd == "startTime";
                    e.detached_start = if start { position } else { None };
                    e.current_ms = if start { None } else { position };
                    e.state = if start {
                        js_string!("running")
                    } else {
                        js_string!("paused")
                    };
                    drop(data);
                    notifications::complete_ready(&obj, false, cx)?;
                }
                "pause" | "play" => {
                    e.detached_start = None;
                    e.state = if cmd == "play" {
                        js_string!("running")
                    } else {
                        js_string!("paused")
                    };
                    e.current_ms.get_or_insert(initial);
                    drop(data);
                    notifications::begin(&obj, cx);
                }
                _ => return Err(exception::create("NotSupportedError", cx)?),
            }
            return Ok(JsValue::undefined());
        }
        if idle {
            e.state = if matches!(cmd, "currentTime" | "pause") {
                js_string!("paused")
            } else {
                js_string!("running")
            };
            e.current_ms = Some(initial);
            e.timeline_ms = now(cx);
        }
        (idle && cmd == "currentTime", prepare)
    };
    let mut active = sync(&obj, None, cx)?;
    if !active && matches!(cmd, "play" | "currentTime") {
        let renew = {
            let mut data = obj.downcast_mut::<Target>().unwrap();
            let e = data.effect.as_mut().unwrap();
            e.kind == 0
                && e.state == "finished"
                && e.program.is_some()
                && renew_program(e).is_some()
        };
        if renew {
            active = sync(&obj, None, cx)?;
        }
    }
    if !active {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if e.kind != 2
            || e.state != "finished"
            || e.id.is_none()
            || e.current_ms.is_none()
            || !matches!(cmd, "play" | "currentTime")
        {
            return Err(exception::create("InvalidStateError", cx)?);
        }
    }
    let (id, mut time, end, mut playing, model, rate) = {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        (
            e.id,
            e.current_ms.unwrap(),
            e.end_ms,
            e.state != "paused" && !seek_from_idle,
            e.script_clock,
            e.effective_rate(),
        )
    };
    match cmd {
        "pause" => playing = false,
        "play" => {
            time = play_position(time, end, rate, cx)?;
            playing = true;
        }
        "finish" => {
            let Some(limit) = (if rate < 0. {
                Some(0.)
            } else {
                end.filter(|_| rate > 0.)
            }) else {
                return Err(exception::create("InvalidStateError", cx)?);
            };
            time = limit;
            playing = true;
        }
        "startTime" => {
            let data = obj.downcast_ref::<Target>().unwrap();
            time = (if model {
                now(cx)
            } else {
                data.effect.as_ref().unwrap().timeline_ms
            } - position.unwrap())
                * rate;
            playing = true;
        }
        "currentTime" => time = position.unwrap(),
        _ => unreachable!(),
    }
    if prepare {
        if cmd == "pause" && !seek_from_idle {
            let mut data = obj.downcast_mut::<Target>().unwrap();
            let e = data.effect.as_mut().unwrap();
            e.notifications.pause_start = start_time(e);
        }
        notifications::begin(&obj, cx);
    }
    if model {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        e.current_ms = Some(time);
        e.timeline_ms = now(cx);
        e.state = if playing {
            js_string!("running")
        } else {
            js_string!("paused")
        };
        sample_model(e, cx);
        drop(data);
        settle(&obj, cx)?;
        return after_update(&obj, cmd, cx);
    }
    let Some(id) = id else {
        return Err(exception::create("InvalidStateError", cx)?);
    };
    let command = json!({"id":id,"time":time/1000.,"playing":playing});
    if !sync(&obj, Some(command), cx)? {
        if !active || !playing || !end.is_some_and(|end| time >= end) {
            return Err(exception::create("InvalidStateError", cx)?);
        }
        // A transition, or animation without forwards fill, is removed
        // during this layout. Its JS object keeps its resolved time.
        let mut value = obj.downcast_mut::<Target>().unwrap();
        let e = value.effect.as_mut().unwrap();
        e.state = js_string!("finished");
        e.current_ms = Some(time);
        drop(value);
        settle(&obj, cx)?;
    } else if !active {
        let owner = obj
            .downcast_ref::<Target>()
            .unwrap()
            .effect
            .as_ref()
            .unwrap()
            .owner
            .clone()
            .unwrap();
        let mut data = owner.downcast_mut::<Target>().unwrap();
        if !data.effects.contains(&obj) {
            data.effects.push(obj.clone());
        }
    }
    after_update(&obj, cmd, cx)
}

fn after_update(obj: &JsObject, cmd: &str, cx: &mut Context) -> JsResult<JsValue> {
    if cmd == "finish" {
        notifications::commit(obj, cx)?;
    } else if cmd == "startTime"
        || (cmd == "currentTime"
            && obj
                .downcast_ref::<Target>()
                .unwrap()
                .effect
                .as_ref()
                .unwrap()
                .state
                == "paused")
    {
        notifications::complete_ready(obj, false, cx)?;
    }
    Ok(JsValue::undefined())
}

pub(super) fn install(class: &mut ClassBuilder<'_>) {
    for method in ["pause", "play", "finish", "cancel", "reverse"] {
        class.method(
            JsString::from(method),
            0,
            NativeFunction::from_copy_closure(move |this, _, cx| update(this, method, None, cx)),
        );
    }
    for name in ["startTime", "currentTime"] {
        let get = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, cx| {
                read(this, name == "startTime", cx)
            }),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                update(this, name, Some(args.get_or_undefined(0)), cx)
            }),
        )
        .length(1)
        .build();
        class.accessor(JsString::from(name), Some(get), Some(set), ACCESS);
    }
    let rate_get = FunctionObjectBuilder::new(
        class.context().realm(),
        NativeFunction::from_copy_closure(|this, _, _| {
            let obj = receiver(this)?;
            let rate = obj
                .downcast_ref::<Target>()
                .unwrap()
                .effect
                .as_ref()
                .unwrap()
                .rate;
            Ok(rate.into())
        }),
    )
    .build();
    class.method(
        js_string!("updatePlaybackRate"),
        1,
        NativeFunction::from_copy_closure(|this, args, cx| change_rate(this, args, true, cx)),
    );
    let rate_set = FunctionObjectBuilder::new(
        class.context().realm(),
        NativeFunction::from_copy_closure(|this, args, cx| change_rate(this, args, false, cx)),
    )
    .length(1)
    .build();
    class.accessor(
        js_string!("playbackRate"),
        Some(rate_get),
        Some(rate_set),
        ACCESS,
    );
    for key in [
        "id",
        "timeline",
        "ready",
        "pending",
        "finished",
        "effect",
        "overallProgress",
    ] {
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, cx| {
                let obj = receiver(this)?;
                match key {
                    "id" => Ok(obj
                        .downcast_ref::<Target>()
                        .unwrap()
                        .effect
                        .as_ref()
                        .unwrap()
                        .label
                        .clone()
                        .into()),
                    "effect" => keyframes::get(&obj, cx),
                    "finished" => finished(&obj, cx),
                    "pending" => Ok(obj
                        .downcast_ref::<Target>()
                        .unwrap()
                        .effect
                        .as_ref()
                        .unwrap()
                        .notifications
                        .pending
                        .into()),
                    "overallProgress" => overall_progress(&obj, cx),
                    "timeline" => {
                        if obj
                            .downcast_ref::<Target>()
                            .unwrap()
                            .effect
                            .as_ref()
                            .unwrap()
                            .null_timeline
                        {
                            Ok(JsValue::null())
                        } else {
                            timeline(cx)
                        }
                    }
                    _ => notifications::ready(&obj, cx),
                }
            }),
        )
        .build();
        let setter = matches!(key, "id" | "effect" | "timeline").then(|| {
            FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let obj = receiver(this)?;
                    if key == "timeline" {
                        return set_timeline(&obj, args.get_or_undefined(0), cx);
                    }
                    if key == "effect" {
                        let value = args.get_or_undefined(0);
                        let key = if value.is_null_or_undefined() {
                            None
                        } else {
                            Some(
                                value
                                    .as_object()
                                    .filter(|o| o.is::<keyframes::Effect>())
                                    .ok_or_else(|| invalid("Expected AnimationEffect"))?,
                            )
                        };
                        keyframes::assign(&obj, key, cx)?;
                        return Ok(JsValue::undefined());
                    }
                    let label = args.get_or_undefined(0).to_string(cx)?;
                    obj.downcast_mut::<Target>()
                        .unwrap()
                        .effect
                        .as_mut()
                        .unwrap()
                        .label = label;
                    Ok(JsValue::undefined())
                }),
            )
            .length(1)
            .build()
        });
        class.accessor(JsString::from(key), Some(getter), setter, ACCESS);
    }
}
