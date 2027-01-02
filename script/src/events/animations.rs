// Identity for CSS effects shared by Element.getAnimations and the
// AnimationEvent/TransitionEvent payloads. Timing stays in the host.
use super::*;
pub(super) mod create;
mod easing;
mod frames;
mod iteration;
mod keyframes;
mod notifications;
mod overall;
pub(super) mod playback;
mod timing;
use boa_engine::{JsSymbol, object::builtins::JsArray};

#[derive(Trace, Finalize)]
pub(super) struct Info {
    kind: u8,
    name: JsString,
    pseudo: JsString,
    state: JsString,
    owner: Option<JsObject>,
    id: Option<u64>,
    current_ms: Option<f64>,
    end_ms: Option<f64>,
    timeline_ms: f64,
    keyframes: Option<JsObject>,
    #[unsafe_ignore_trace]
    timing: timing::Timing,
    script_clock: bool,
    null_timeline: bool,
    detached_start: Option<f64>,
    rate: f64,
    pending_rate: Option<f64>,
    label: JsString,
    program: Option<(String, String)>,
    notifications: notifications::State,
    finished: Option<boa_engine::object::builtins::JsPromise>,
    callbacks: Option<boa_engine::builtins::promise::ResolvingFunctions>,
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
        let timeline = args.get_or_undefined(1);
        if K != 0 || (!timeline.is_null_or_undefined() && *timeline != playback::timeline(cx)?) {
            return Err(invalid("Unsupported animation constructor"));
        }
        let proto = target
            .as_object()
            .ok_or_else(|| invalid("Expected new"))?
            .get(js_string!("prototype"), cx)?
            .as_object();
        let arg = args.get_or_undefined(0);
        let obj = if arg.is_null_or_undefined() {
            make::<0>("", "", "idle", cx)?
        } else {
            let key = arg
                .as_object()
                .filter(|o| o.is::<keyframes::Effect>())
                .ok_or_else(|| invalid("Expected KeyframeEffect"))?;
            create::attach(key, false, cx)?
        };
        {
            let mut value = obj.downcast_mut::<Target>().unwrap();
            let e = value.effect.as_mut().unwrap();
            e.null_timeline = timeline.is_null();
            e.script_clock |= e.null_timeline;
            if e.keyframes.is_none() {
                e.script_clock = true;
                e.end_ms = Some(0.);
            }
        }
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
        if K == 0 {
            playback::install(class);
        }
        let key = match K {
            1 => "animationName",
            2 => "transitionProperty",
            _ => "playState",
        };
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|this, _, cx| {
                let obj = this
                    .as_object()
                    .ok_or_else(|| invalid("Invalid receiver"))?;
                if K == 0
                    && obj
                        .downcast_ref::<Target>()
                        .is_some_and(|t| t.effect.is_some())
                {
                    playback::sync(&obj, None, cx)?;
                }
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
    keyframes::install(cx)?;
    register::<0, Target>(cx)?;
    let proto = cx.get_global_class::<Interface<0>>().unwrap().prototype();
    bindings::handler(&proto, "cancel", cx)?;
    bindings::handler(&proto, "finish", cx)?;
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
        owner: None,
        id: None,
        current_ms: None,
        end_ms: None,
        timeline_ms: 0.,
        keyframes: None,
        timing: Default::default(),
        script_clock: false,
        null_timeline: false,
        detached_start: None,
        rate: 1.,
        pending_rate: None,
        label: js_string!(),
        program: None,
        notifications: Default::default(),
        finished: None,
        callbacks: None,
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
    id: Option<u64>,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let kind = if transition { 2 } else { 1 };
    let mut owner = node.downcast_mut::<Target>().unwrap();
    for item in &owner.effects {
        let mut value = item.downcast_mut::<Target>().unwrap();
        let e = value.effect.as_mut().unwrap();
        if (e.kind == kind || (kind == 1 && e.program.is_some()))
            && e.name == name
            && e.pseudo == pseudo
            && (id.is_none() || e.id.is_none() || e.id == id)
        {
            if e.id.is_none() || (id.is_none() && state != "running") {
                e.state = state.into();
            }
            return Ok(item.clone());
        }
    }
    let item = if transition {
        make::<2>(name, pseudo, state, cx)?
    } else {
        make::<1>(name, pseudo, state, cx)?
    };
    item.downcast_mut::<Target>()
        .unwrap()
        .effect
        .as_mut()
        .unwrap()
        .owner = Some(node.clone());
    owner.effects.push(item.clone());
    Ok(item)
}

// A layout flush can queue events for a private rule before script moves
// the effect. Match the old name and node until its terminal event arrives.
fn retire(node: &JsObject, name: &JsString) {
    let Some(id) = private_id(&name.to_std_string_lossy()) else {
        return;
    };
    let mut data = node.downcast_mut::<Target>().unwrap();
    let names = data.retired.get_or_insert_default();
    // Detached or finished effects may never send a cancellation.
    if names.len() >= 4096 {
        names.pop_first();
    }
    names.insert(id);
}

fn private_id(name: &str) -> Option<u64> {
    name.strip_prefix("--cr-motion-")?.parse().ok()
}

// A paused sample for a script-timed effect has no public CSS identity.
fn is_sample(node: &JsObject, name: &str) -> bool {
    private_id(name).is_some()
        && node
            .downcast_ref::<Target>()
            .unwrap()
            .effects
            .iter()
            .any(|item| {
                let data = item.downcast_ref::<Target>().unwrap();
                let e = data.effect.as_ref().unwrap();
                e.script_clock && e.program.is_some() && e.name == name
            })
}

pub(super) fn retired(node: &JsObject, name: &str, kind: &str) -> bool {
    let Some(id) = private_id(name) else {
        return false;
    };
    if is_sample(node, name) {
        return true;
    }
    let mut data = node.downcast_mut::<Target>().unwrap();
    let Some(names) = data.retired.as_mut() else {
        return false;
    };
    if matches!(kind, "animationend" | "animationcancel") {
        names.remove(&id)
    } else {
        names.contains(&id)
    }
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
    let obj = find(node, transition, name, pseudo, state, None, cx)?;
    // An end event may have been queued before the same object was replayed.
    let bound = obj
        .downcast_ref::<Target>()
        .unwrap()
        .effect
        .as_ref()
        .unwrap()
        .id
        .is_some();
    if state == "finished" && bound && playback::sync(&obj, None, cx)? {
        return Ok(obj);
    }
    if state == "finished" {
        let mut data = obj.downcast_mut::<Target>().unwrap();
        let e = data.effect.as_mut().unwrap();
        e.current_ms = e.end_ms;
    }
    if state != "running" {
        playback::settle(&obj, cx)?;
    }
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
            if !t && is_sample(node, name) {
                continue;
            }
            let item = find(node, t, name, "", state, row[3].as_u64(), cx)?;
            playback::refresh(&item, row, result);
            playback::settle(&item, cx)?;
            current.push(item);
        }
    }
    node.downcast_mut::<Target>()
        .unwrap()
        .effects
        .retain(|obj| {
            let value = obj.downcast_ref::<Target>().unwrap();
            let effect = value.effect.as_ref().unwrap();
            effect.program.is_some()
                || effect.script_clock
                || !effect.pseudo.is_empty()
                || current.contains(obj)
        });
    let candidates = node.downcast_ref::<Target>().unwrap().effects.clone();
    for item in candidates {
        let model = item
            .downcast_ref::<Target>()
            .unwrap()
            .effect
            .as_ref()
            .unwrap()
            .script_clock;
        if model && !current.contains(&item) {
            playback::sync(&item, None, cx)?;
            let include = {
                let value = item.downcast_ref::<Target>().unwrap();
                let effect = value.effect.as_ref().unwrap();
                effect.state != "idle"
                    && (effect.state != "finished"
                        || matches!(effect.timing.fill(), "forwards" | "both"))
            };
            if include {
                current.push(item)
            }
        }
    }
    Ok(JsArray::from_iter(current.into_iter().map(JsValue::from), cx).into())
}

impl Info {
    fn effective_rate(&self) -> f64 {
        self.pending_rate.unwrap_or(self.rate)
    }

    pub(super) fn scripted(&self) -> bool {
        self.program.is_some()
    }
}

// Effects with no active renderer record do not generate CSS end events.
// Wake for completion listeners or a change of the painted fill phase.
#[derive(Default)]
struct Pending(Vec<JsObject>);

fn needs_tick(data: &Target) -> bool {
    data.effect.as_ref().is_some_and(|e| {
        e.script_clock
            && !e.null_timeline
            && e.state == "running"
            && (e.program.is_some()
                || e.callbacks.is_some()
                || data.listeners.iter().any(|l| l.name == "finish"))
    })
}

pub(super) fn watch(obj: &JsObject, cx: &mut Context) {
    if obj
        .downcast_ref::<Target>()
        .is_some_and(|data| needs_tick(&data))
    {
        playback::track(obj, cx);
    }
}

pub(crate) fn tick(cx: &mut Context) -> JsResult<()> {
    let Some(queue) = cx.get_data::<Pending>() else {
        return Ok(());
    };
    for obj in queue.0.clone() {
        if obj
            .downcast_ref::<Target>()
            .unwrap()
            .effect
            .as_ref()
            .is_some_and(|e| e.script_clock)
        {
            playback::sync(&obj, None, cx)?;
        }
    }
    if let Some(queue) = cx.host_defined_mut().get_mut::<Pending>() {
        queue
            .0
            .retain(|obj| needs_tick(&obj.downcast_ref::<Target>().unwrap()));
    }
    Ok(())
}

// Live pages need a wakeup for painting. A virtual-time pump instead
// samples once at its requested deadline, even with no intervening JS task.
pub(crate) fn schedule(cx: &Context) -> (Option<u64>, bool) {
    let Some(queue) = cx.get_data::<Pending>() else {
        return (None, false);
    };
    let now = playback::now(cx);
    let mut paint = false;
    let mut delay = queue
        .0
        .iter()
        .filter_map(|obj| {
            let data = obj.downcast_ref::<Target>()?;
            let e = data.effect.as_ref()?;
            let rate = e.effective_rate();
            if !needs_tick(&data) || rate == 0. {
                return None;
            }
            paint |= e.program.is_some() && e.timing.active() > 0.;
            let end = if rate < 0. { 0. } else { e.end_ms? };
            let left = (end - e.current_ms?) / rate - (now - e.timeline_ms);
            Some(((left * 1000.).ceil() as u64).max(1))
        })
        .min();
    if paint && crate::timers::virtual_elapsed(cx).is_none() {
        delay = Some(delay.unwrap_or(u64::MAX).min(1_000_000 / 60));
    }
    (delay, paint)
}
