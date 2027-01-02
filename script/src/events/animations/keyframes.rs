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
    pub css: String,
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
                        (e.current_ms.filter(|_| e.state != "idle"), e.rate < 0.)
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
                        if (timing.active() == 0.) != e.model_only {
                            return Err(exception::create("NotSupportedError", cx)?);
                        }
                        *declaration =
                            create::declaration_for(&e.name.to_std_string_lossy(), &timing)?;
                    }
                    e.timing = timing.clone();
                    e.end_ms = Some(timing.end()).filter(|n| n.is_finite());
                    if e.model_only && e.state == "finished" {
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
            && let Some(e) = o.downcast_ref::<Effect>()
        {
            return Ok(Self {
                target: e.target.clone(),
                animation: None,
                timing: e.timing.clone(),
                css: e.css.clone(),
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
        let css = create::frames(frames, cx)?;
        Ok(Self {
            target,
            animation: None,
            timing,
            css,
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
        class.accessor(js_string!("target"), Some(getter), None, ACCESS);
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
            css: String::new(),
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
