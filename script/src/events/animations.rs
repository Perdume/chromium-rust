// Identity for CSS effects shared by Element.getAnimations and the
// AnimationEvent/TransitionEvent payloads. Timing stays in the host.
use super::*;
use boa_engine::{JsSymbol, object::builtins::JsArray};

#[derive(Trace, Finalize)]
pub(super) struct Info {
    kind: u8,
    name: JsString,
    pseudo: JsString,
    state: JsString,
}

#[derive(Trace, Finalize, JsData)]
struct Interface<const K: u8>;

impl<const K: u8> Class for Interface<K> {
    const NAME: &'static str = match K {
        1 => "CSSAnimation",
        2 => "CSSTransition",
        _ => "Animation",
    };
    const LENGTH: usize = 0;
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn construct(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsObject> {
        if K != 0
            || !args.get_or_undefined(0).is_null_or_undefined()
            || !args.get_or_undefined(1).is_null_or_undefined()
        {
            return Err(invalid("Unsupported animation constructor"));
        }
        let proto = target
            .as_object()
            .ok_or_else(|| invalid("Expected new"))?
            .get(js_string!("prototype"), cx)?
            .as_object();
        let obj = make::<0>("", "", "idle", cx)?;
        if let Some(proto) = proto {
            obj.set_prototype(Some(proto));
        }
        Ok(obj)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        let key = match K {
            1 => "animationName",
            2 => "transitionProperty",
            _ => "playState",
        };
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|this, _, _| {
                let obj = this
                    .as_object()
                    .ok_or_else(|| invalid("Invalid receiver"))?;
                let target = obj
                    .downcast_ref::<Target>()
                    .ok_or_else(|| invalid("Expected Animation"))?;
                let effect = target
                    .effect
                    .as_ref()
                    .filter(|e| K == 0 || e.kind == K)
                    .ok_or_else(|| invalid("Wrong animation type"))?;
                Ok(if K == 0 {
                    effect.state.clone()
                } else {
                    effect.name.clone()
                }
                .into())
            }),
        )
        .build();
        class.accessor(JsString::from(key), Some(getter), None, ACCESS);
        Ok(())
    }
}

fn register<const K: u8, B: Class>(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Interface<K>>()?;
    let class = cx.get_global_class::<Interface<K>>().unwrap();
    let base = cx.get_global_class::<B>().unwrap();
    class.prototype().set_prototype(Some(base.prototype()));
    class.constructor().set_prototype(Some(base.constructor()));
    Ok(())
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    register::<0, Target>(cx)?;
    register::<1, Interface<0>>(cx)?;
    register::<2, Interface<0>>(cx)
}

fn make<const K: u8>(
    name: &str,
    pseudo: &str,
    state: &str,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let effect = Info {
        kind: K,
        name: name.into(),
        pseudo: pseudo.into(),
        state: state.into(),
    };
    let obj = Target::from_data(Target::default(), cx)?;
    obj.downcast_mut::<Target>().unwrap().effect = Some(effect);
    obj.set_prototype(Some(
        cx.get_global_class::<Interface<K>>().unwrap().prototype(),
    ));
    Ok(obj)
}

pub(super) fn optional(v: JsValue) -> JsResult<JsValue> {
    if v.is_null_or_undefined() {
        return Ok(JsValue::null());
    }
    if !v.as_object().is_some_and(|o| {
        o.downcast_ref::<Target>()
            .is_some_and(|t| t.effect.is_some())
    }) {
        return Err(invalid("Expected Animation"));
    }
    Ok(v)
}

fn find(
    node: &JsObject,
    transition: bool,
    name: &str,
    pseudo: &str,
    state: &str,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let kind = if transition { 2 } else { 1 };
    let mut owner = node.downcast_mut::<Target>().unwrap();
    for item in &owner.effects {
        let mut value = item.downcast_mut::<Target>().unwrap();
        let e = value.effect.as_mut().unwrap();
        if e.kind == kind && e.name == name && e.pseudo == pseudo {
            e.state = state.into();
            return Ok(item.clone());
        }
    }
    let item = if transition {
        make::<2>(name, pseudo, state, cx)?
    } else {
        make::<1>(name, pseudo, state, cx)?
    };
    owner.effects.push(item.clone());
    Ok(item)
}

pub(super) fn for_event(
    node: &JsObject,
    kind: &str,
    name: &str,
    pseudo: &str,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let state = if kind.ends_with("cancel") {
        "idle"
    } else if kind.ends_with("end") {
        "finished"
    } else {
        "running"
    };
    let transition = kind.starts_with("transition");
    let obj = find(node, transition, name, pseudo, state, cx)?;
    if state == "idle" || (transition && state == "finished") {
        node.downcast_mut::<Target>()
            .unwrap()
            .effects
            .retain(|item| item != &obj);
    }
    Ok(obj)
}

pub(super) fn list(
    node: &JsObject,
    result: &serde_json::Value,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let mut current = vec![];
    for row in result["effects"].as_array().into_iter().flatten() {
        if let (Some(t), Some(name), Some(state)) =
            (row[0].as_bool(), row[1].as_str(), row[2].as_str())
        {
            current.push(find(node, t, name, "", state, cx)?);
        }
    }
    node.downcast_mut::<Target>()
        .unwrap()
        .effects
        .retain(|obj| {
            let value = obj.downcast_ref::<Target>().unwrap();
            let effect = value.effect.as_ref().unwrap();
            !effect.pseudo.is_empty() || current.contains(obj)
        });
    Ok(JsArray::from_iter(current.into_iter().map(JsValue::from), cx).into())
}
