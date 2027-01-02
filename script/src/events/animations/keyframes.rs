// Blink AnimationEffect and KeyframeEffect. The effect owns the timing
// dictionary even when not associated with a running animation.
use super::*;
use timing::Timing;

#[derive(Trace, Finalize, JsData)]
pub(super) struct Effect {
    pub target: Option<JsObject>,
    pub animation: Option<JsObject>,
    #[unsafe_ignore_trace]
    pub timing: Timing,
    #[unsafe_ignore_trace]
    pub frames: frames::Frames,
    pub composite: String,
    pub iteration_composite: String,
}

#[derive(Trace, Finalize, JsData)]
struct Base;

fn receiver(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Effect>())
        .ok_or_else(|| invalid("Expected AnimationEffect"))
}

impl Class for Base {
    const NAME: &'static str = "AnimationEffect";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("AnimationEffect"),
            Attribute::CONFIGURABLE,
        );
        for method in ["getTiming", "getComputedTiming"] {
            class.method(
                JsString::from(method),
                0,
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let obj = receiver(this)?;
                    let animation = obj.downcast_ref::<Effect>().unwrap().animation.clone();
                    let (time, backwards) = if let Some(a) = animation {
                        playback::sync(&a, None, cx)?;
                        let data = a.downcast_ref::<Target>().unwrap();
                        let e = data.effect.as_ref().unwrap();
                        (
                            e.current_ms.filter(|_| e.state != "idle"),
                            e.effective_rate() < 0.,
                        )
                    } else {
                        (None, false)
                    };
                    let timing = obj.downcast_ref::<Effect>().unwrap().timing.clone();
                    Ok(timing.dictionary(method == "getComputedTiming", time, backwards, cx))
                }),
            );
        }
        class.method(
            js_string!("updateTiming"),
            0,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let obj = receiver(this)?;
                let options = args.get_or_undefined(0);
                if !options.is_null_or_undefined() && !options.is_object() {
                    return Err(invalid("Expected timing options"));
                }
                let prev = obj.downcast_ref::<Effect>().unwrap().timing.clone();
                let timing = prev.parse(options, cx)?;
                let animation = obj.downcast_ref::<Effect>().unwrap().animation.clone();
                if let Some(a) = &animation {
                    playback::sync(a, None, cx)?;
                    let mut data = a.downcast_mut::<Target>().unwrap();
                    let e = data.effect.as_mut().unwrap();
                    if e.kind != 0 {
                        return Err(exception::create("NotSupportedError", cx)?);
                    }
                    if let Some((_, declaration)) = &mut e.program {
                        if !e.script_clock && timing.active() == 0. {
                            return Err(exception::create("NotSupportedError", cx)?);
                        }
                        *declaration =
                            create::declaration_for(&e.name.to_std_string_lossy(), &timing)?;
                    }
                    e.timing = timing.clone();
                    e.end_ms = Some(timing.end()).filter(|n| n.is_finite());
                    if e.script_clock && e.state == "finished" {
                        e.state = js_string!("running")
                    }
                }
                obj.downcast_mut::<Effect>().unwrap().timing = timing;
                if let Some(a) = animation {
                    playback::sync(&a, None, cx)?;
                }
                Ok(JsValue::undefined())
            }),
        );
        Ok(())
    }
}

impl Class for Effect {
    const NAME: &'static str = "KeyframeEffect";
    const LENGTH: usize = 2;
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let first = required(args, 0)?;
        if let Some(o) = first.as_object()
            && o.is::<Effect>()
        {
            refresh_rule(&o, cx)?;
            let e = o.downcast_ref::<Effect>().unwrap();
            return Ok(Self {
                target: e.target.clone(),
                animation: None,
                timing: e.timing.clone(),
                frames: e.frames.clone(),
                composite: e.composite.clone(),
                iteration_composite: e.iteration_composite.clone(),
            });
        }
        let target = if first.is_null_or_undefined() {
            None
        } else {
            let el = dom::node(first)?;
            if dom::kind(&el) != 1 {
                return Err(invalid("Expected Element"));
            }
            Some(el)
        };
        let frames = required(args, 1)?;
        let timing = Timing::default().parse(args.get_or_undefined(2), cx)?;
        let (composite, iteration_composite) = options(args.get_or_undefined(2), cx)?;
        let frames = frames::Frames::parse(frames, cx)?;
        Ok(Self {
            target,
            animation: None,
            timing,
            frames,
            composite,
            iteration_composite,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            js_string!("KeyframeEffect"),
            Attribute::CONFIGURABLE,
        );
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|this, _, _| {
                let obj = receiver(this)?;
                let target = obj.downcast_ref::<Effect>().unwrap().target.clone();
                Ok(target.map_or_else(JsValue::null, JsValue::from))
            }),
        )
        .build();
        let setter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|this, args, cx| {
                let obj = receiver(this)?;
                let v = args.get_or_undefined(0);
                let target = if v.is_null_or_undefined() {
                    None
                } else {
                    let el = dom::node(v)?;
                    if dom::kind(&el) != 1 {
                        return Err(invalid("Expected Element"));
                    }
                    Some(el)
                };
                let frames = {
                    let e = obj.downcast_ref::<Effect>().unwrap();
                    if e.target == target {
                        return Ok(JsValue::undefined());
                    }
                    e.frames.clone()
                };
                replace(&obj, frames, target, cx)?;
                Ok(JsValue::undefined())
            }),
        )
        .length(1)
        .build();
        class.accessor(js_string!("target"), Some(getter), Some(setter), ACCESS);
        class.method(
            js_string!("getKeyframes"),
            0,
            NativeFunction::from_copy_closure(|this, _, cx| {
                let obj = receiver(this)?;
                refresh_rule(&obj, cx)?;
                let e = obj.downcast_ref::<Effect>().unwrap();
                Ok(e.frames.array(cx))
            }),
        );
        class.method(
            js_string!("setKeyframes"),
            1,
            NativeFunction::from_copy_closure(|this, args, cx| {
                let obj = receiver(this)?;
                let frames = frames::Frames::parse(required(args, 0)?, cx)?;
                let target = obj.downcast_ref::<Effect>().unwrap().target.clone();
                replace(&obj, frames, target, cx)?;
                Ok(JsValue::undefined())
            }),
        );
        for (name, iter) in [("composite", false), ("iterationComposite", true)] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = receiver(this)?;
                    let e = obj.downcast_ref::<Effect>().unwrap();
                    Ok(JsString::from(if iter {
                        e.iteration_composite.as_str()
                    } else {
                        e.composite.as_str()
                    })
                    .into())
                }),
            )
            .build();
            let set = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let obj = receiver(this)?;
                    let word = args
                        .get_or_undefined(0)
                        .to_string(cx)?
                        .to_std_string_lossy();
                    if matches!(word.as_str(), "replace" | "accumulate") || !iter && word == "add" {
                        let mut e = obj.downcast_mut::<Effect>().unwrap();
                        if iter {
                            e.iteration_composite = word
                        } else {
                            e.composite = word
                        }
                    }
                    Ok(JsValue::undefined())
                }),
            )
            .length(1)
            .build();
            class.accessor(JsString::from(name), Some(get), Some(set), ACCESS);
        }
        Ok(())
    }
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Base>()?;
    cx.register_global_class::<Effect>()?;
    let class = cx.get_global_class::<Effect>().unwrap();
    let base = cx.get_global_class::<Base>().unwrap();
    class.prototype().set_prototype(Some(base.prototype()));
    class.constructor().set_prototype(Some(base.constructor()));
    Ok(())
}

pub(super) fn get(obj: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    playback::sync(obj, None, cx)?;
    let (owner, timing) = {
        let data = obj.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if let Some(k) = &e.keyframes {
            return Ok(k.clone().into());
        }
        if e.kind == 0 {
            return Ok(JsValue::null());
        }
        (e.owner.clone(), e.timing.clone())
    };
    let key = Effect::from_data(
        Effect {
            target: owner,
            animation: Some(obj.clone()),
            timing,
            frames: Default::default(),
            composite: "replace".into(),
            iteration_composite: "replace".into(),
        },
        cx,
    )?;
    obj.downcast_mut::<Target>()
        .unwrap()
        .effect
        .as_mut()
        .unwrap()
        .keyframes = Some(key.clone());
    Ok(key.into())
}

pub(super) fn options(v: &JsValue, cx: &mut Context) -> JsResult<(String, String)> {
    let mut composite = "replace".to_owned();
    let mut iteration = composite.clone();
    if let Some(o) = v.as_object() {
        let c = o.get(js_string!("composite"), cx)?;
        if !c.is_undefined() {
            composite = frames::composite(&c, false, cx)?
        }
        let c = o.get(js_string!("iterationComposite"), cx)?;
        if !c.is_undefined() {
            iteration = frames::composite(&c, false, cx)?;
            if iteration == "add" {
                return Err(invalid("Invalid iteration composite"));
            }
        }
    }
    Ok((composite, iteration))
}

fn refresh_rule(obj: &JsObject, cx: &mut Context) -> JsResult<()> {
    let animation = obj.downcast_ref::<Effect>().unwrap().animation.clone();
    let Some(a) = animation else { return Ok(()) };
    let (target, id) = {
        let data = a.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if e.kind != 1 {
            return Ok(());
        }
        (e.owner.clone(), e.id)
    };
    if let (Some(node), Some(id)) = (target, id) {
        let result =
            dom::fonts::effect_query(&node, Some(serde_json::json!({"readFrames":id})), cx)?;
        if let Some(list) = result.get("keyframes") {
            obj.downcast_mut::<Effect>().unwrap().frames = frames::Frames::from_rule(list);
        }
    }
    Ok(())
}

// Replacement and retargeting share one commit point. Validate the new
// program before unlinking the old owner. A newly created renderer effect
// must inherit the previous position and play state, even when paused.
fn replace(
    obj: &JsObject,
    frames: frames::Frames,
    target: Option<JsObject>,
    cx: &mut Context,
) -> JsResult<()> {
    let animation = obj.downcast_ref::<Effect>().unwrap().animation.clone();
    let Some(a) = animation else {
        let mut data = obj.downcast_mut::<Effect>().unwrap();
        data.frames = frames;
        data.target = target;
        return Ok(());
    };
    update(a, Some(obj.clone()), Some(frames), target, cx)
}

// Blink Animation::setEffect. Each effect has at most one associated
// animation. Detaching it does not cancel the old animation or reset time.
pub(super) fn assign(a: &JsObject, key: Option<JsObject>, cx: &mut Context) -> JsResult<()> {
    {
        let data = a.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if e.kind != 0 {
            return Err(exception::create("NotSupportedError", cx)?);
        }
        if e.keyframes == key {
            return Ok(());
        }
    }
    let target = key
        .as_ref()
        .and_then(|obj| obj.downcast_ref::<Effect>().unwrap().target.clone());
    update(a.clone(), key, None, target, cx)
}

fn update(
    a: JsObject,
    key: Option<JsObject>,
    frames: Option<frames::Frames>,
    target: Option<JsObject>,
    cx: &mut Context,
) -> JsResult<()> {
    playback::sync(&a, None, cx)?;
    let (timing, previous, css) = match &key {
        Some(obj) => {
            let data = obj.downcast_ref::<Effect>().unwrap();
            (
                data.timing.clone(),
                data.animation.clone(),
                frames.as_ref().unwrap_or(&data.frames).stylesheet(),
            )
        }
        None => (Timing::default(), None, String::new()),
    };
    let painted = !css.is_empty() && target.is_some();
    let (old, changed, name, program) = {
        let data = a.downcast_ref::<Target>().unwrap();
        let e = data.effect.as_ref().unwrap();
        if e.kind != 0 {
            return Err(exception::create("NotSupportedError", cx)?);
        }
        let old = e.owner.clone();
        let changed = old != target || painted != e.program.is_some() || e.keyframes != key;
        let name = if changed {
            create::next_name()
        } else {
            e.name.to_std_string_lossy()
        };
        let program = if painted {
            Some((
                format!("@keyframes {name} {{{css}}}"),
                create::declaration_for(&name, &timing)?,
            ))
        } else {
            None
        };
        (old, changed, name, program)
    };
    // Validate both sides before touching either association.
    if let Some(previous) = previous
        && previous != a
    {
        assign(&previous, None, cx)?;
    }
    let (position, playing, running) = {
        let mut data = a.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        if e.keyframes != key {
            if let Some(old_key) = e.keyframes.take() {
                old_key.downcast_mut::<Effect>().unwrap().animation = None;
            }
            e.keyframes = key.clone();
            e.end_ms = Some(timing.end()).filter(|v| v.is_finite());
            e.timing = timing;
            if e.state == "finished" {
                e.state = js_string!("running");
            }
        }
        if changed {
            if e.program.is_some()
                && e.state != "idle"
                && let Some(owner) = &old
            {
                retire(owner, &e.name);
            }
            e.name = name.as_str().into();
        }
        e.program = program;
        e.owner = target.clone();
        e.script_clock = !painted
            || e.timing.active() == 0.
            || e.null_timeline
            || e.script_clock && !changed
            || e.rate != 1.
            || e.pending_rate.is_some();
        if changed {
            e.id = None;
            e.timeline_ms = playback::now(cx);
        }
        (e.current_ms, e.state != "paused", e.state != "idle")
    };
    if old != target {
        if let Some(o) = &old {
            o.downcast_mut::<Target>()
                .unwrap()
                .effects
                .retain(|item| item != &a);
        }
        if let Some(o) = &target {
            o.downcast_mut::<Target>().unwrap().effects.push(a.clone());
        }
    }
    if let Some(obj) = key {
        let mut data = obj.downcast_mut::<Effect>().unwrap();
        data.animation = Some(a.clone());
        if let Some(frames) = frames {
            data.frames = frames;
        }
        data.target = target.clone();
    }
    // Removing the painted rule also removes its renderer deadline.
    // A finish listener alone must keep the document timer alive.
    watch(&a, cx);
    if !running {
        return Ok(());
    }
    if !painted && changed {
        if let Some(o) = old {
            dom::fonts::effect_query(&o, None, cx)?;
        }
        playback::sync(&a, None, cx)?;
    } else if painted
        && playback::sync(&a, None, cx)?
        && changed
        && let Some(time) = position
    {
        let id = a
            .downcast_ref::<Target>()
            .unwrap()
            .effect
            .as_ref()
            .unwrap()
            .id;
        if let Some(id) = id {
            playback::sync(
                &a,
                Some(serde_json::json!({"id":id,"time":time/1000.,"playing":playing})),
                cx,
            )?;
        }
    }
    Ok(())
}
