// CSS effects on a document timeline, at a playback rate of one.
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

// Resolve outside the Target borrow. Promise resolution can run user code
// (for example, a custom getter for "then" on the animation).
pub(super) fn settle(obj: &JsObject, cx: &mut Context) -> JsResult<()> {
    let (callbacks, cancelled) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        if e.state != "finished" && e.state != "idle" {
            if e.callbacks.is_none() {
                e.finished = None;
            }
            return Ok(());
        }
        let Some(cb) = e.callbacks.take() else {
            return Ok(());
        };
        if e.state == "idle" {
            e.finished = None;
        }
        (cb, e.state == "idle")
    };
    if cancelled {
        let reason = exception::create("AbortError", cx)?.into_opaque(cx)?;
        callbacks
            .reject
            .call(&JsValue::undefined(), &[reason], cx)?;
    } else {
        callbacks
            .resolve
            .call(&JsValue::undefined(), &[obj.clone().into()], cx)?;
    }
    Ok(())
}

fn finished(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    sync(obj, None, cx)?;
    let (promise, done) = {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        if let Some(p) = &e.finished {
            return Ok(p.clone().into());
        }
        let (p, cb) = boa_engine::object::builtins::JsPromise::new_pending(cx);
        e.finished = Some(p.clone());
        e.callbacks = Some(cb);
        (p, e.state == "finished")
    };
    if done {
        settle(obj, cx)?;
    }
    Ok(promise.into())
}

fn receiver(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| {
            o.downcast_ref::<Target>()
                .is_some_and(|v| v.effect.is_some())
        })
        .ok_or_else(|| invalid("Expected Animation"))
}

pub(super) fn sync(obj: &JsObject, cmd: Option<Value>, cx: &mut Context) -> JsResult<bool> {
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

fn read(this: &JsValue, start: bool, cx: &mut Context) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    sync(&obj, None, cx)?;
    let data = obj.downcast_ref::<Target>().unwrap();
    let e = data.effect.as_ref().unwrap();
    let Some(time) = e.current_ms else {
        return Ok(JsValue::null());
    };
    Ok(if e.state == "idle" || (start && e.state == "paused") {
        JsValue::null()
    } else if start {
        (((e.timeline_ms - time) * 1000.).round() / 1000.).into()
    } else {
        time.into()
    })
}

fn update(
    this: &JsValue,
    cmd: &str,
    value: Option<&JsValue>,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    let mut position = None;
    if let Some(v) = value {
        if cmd == "startTime" && v.is_null_or_undefined() {
            return update(this, "pause", None, cx);
        }
        if v.is_null_or_undefined() {
            if read(this, false, cx)?.is_null() {
                return Ok(JsValue::undefined());
            }
            return Err(invalid("Cannot unset a resolved animation time"));
        }
        let n = v.to_number(cx)?;
        if !n.is_finite() || n.abs() > 9.22e15 {
            return Err(invalid("Invalid animation time"));
        }
        position = Some(n);
    }
    let active = sync(&obj, None, cx)?;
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
    let (id, mut time, end, mut playing) = {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        (
            e.id.unwrap(),
            e.current_ms.unwrap(),
            e.end_ms,
            e.state != "paused",
        )
    };
    match cmd {
        "pause" => playing = false,
        "play" => {
            if time < 0. || end.is_some_and(|end| time >= end) {
                time = 0.;
            }
            playing = true;
        }
        "finish" => {
            let Some(limit) = end else {
                return Err(exception::create("InvalidStateError", cx)?);
            };
            time = limit;
            playing = true;
        }
        "startTime" => {
            let data = obj.downcast_ref::<Target>().unwrap();
            time = data.effect.as_ref().unwrap().timeline_ms - position.unwrap();
            playing = true;
        }
        "currentTime" => time = position.unwrap(),
        _ => unreachable!(),
    }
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
    Ok(JsValue::undefined())
}

pub(super) fn install(class: &mut ClassBuilder<'_>) {
    for method in ["pause", "play", "finish"] {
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
    for key in ["id", "timeline", "ready", "pending", "finished"] {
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
                    "finished" => finished(&obj, cx),
                    "pending" => Ok(false.into()),
                    "timeline" => cx
                        .global_object()
                        .get(js_string!("document"), cx)?
                        .as_object()
                        .ok_or_else(|| invalid("No document"))?
                        .get(js_string!("timeline"), cx),
                    _ => {
                        if let Some(p) = obj
                            .downcast_ref::<Target>()
                            .unwrap()
                            .effect
                            .as_ref()
                            .unwrap()
                            .ready
                            .clone()
                        {
                            return Ok(p.into());
                        }
                        let promise: JsObject =
                            boa_engine::object::builtins::JsPromise::resolve(obj.clone(), cx)?
                                .into();
                        obj.downcast_mut::<Target>()
                            .unwrap()
                            .effect
                            .as_mut()
                            .unwrap()
                            .ready = Some(promise.clone());
                        Ok(promise.into())
                    }
                }
            }),
        )
        .build();
        let setter = (key == "id").then(|| {
            FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(|this, args, cx| {
                    let obj = receiver(this)?;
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
