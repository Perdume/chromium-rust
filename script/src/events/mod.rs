// Blink core/dom/events/{event_target,event_listener_map,registered_event_listener,
// event_dispatcher,event_path}.cc. See upstream/NOTICES and LGPL-2.1.
pub(crate) mod abort;
pub(crate) mod animations;
mod binary_strings;
mod bindings;
mod bitmap;
pub mod dom;
mod event;
mod exception;
pub(crate) mod messaging;
pub(crate) mod numeric;
mod payload;
mod reader;
pub(crate) mod rejections;
mod reporting;
use bindings::handler;
pub use bindings::install;
pub use dom::{connect, document, elements};
pub use reporting::{report, report_at, report_muted};
#[cfg(test)]
mod tests;
use boa_engine::{
    Context, JsArgs, JsData, JsError, JsNativeError, JsResult, JsString, JsValue, NativeFunction,
    class::{Class, ClassBuilder},
    js_string,
    object::{FunctionObjectBuilder, JsObject, ObjectInitializer, builtins::JsFunction},
    property::{Attribute, PropertyDescriptor},
};
use boa_gc::{Finalize, Trace};
use event::Event;

const ACCESS: Attribute = Attribute::CONFIGURABLE.union(Attribute::ENUMERABLE);

fn invalid(message: &'static str) -> JsError {
    JsNativeError::typ().with_message(message).into()
}
fn required(args: &[JsValue], i: usize) -> JsResult<&JsValue> {
    args.get(i)
        .ok_or_else(|| invalid("Missing required argument"))
}
fn nullable(obj: Option<JsObject>) -> JsValue {
    obj.map(Into::into).unwrap_or_else(JsValue::null)
}

struct State {
    window_data: JsObject,
    trusted: JsFunction,
    prototypes: dom::Prototypes,
    active: Option<JsObject>,
    reporting: bool,
    form_get: Option<(String, String)>,
}

#[derive(Trace, Finalize, JsData, Default)]
struct Target {
    offscreen: Option<Box<dom::canvas::offscreen::Offscreen>>,
    dom: Option<dom::Node>,
    parent: Option<JsObject>,
    serial: u64,
    listeners: Vec<Listener>,
    clicking: bool,
    effect: Option<animations::Info>,
    effects: Vec<JsObject>,
    #[unsafe_ignore_trace]
    #[allow(
        clippy::box_collection,
        reason = "keep the cost to one pointer on nodes that never run effects"
    )]
    retired: Option<Box<std::collections::BTreeSet<u64>>>,
}

#[derive(Trace, Finalize)]
struct Listener {
    name: JsString,
    serial: u64,
    callback: JsObject,
    capture: bool,
    once: bool,
    passive: bool,
    attribute: bool,
    _hook: Option<boa_gc::Gc<abort::Hook>>,
}

fn storage(obj: &JsObject, cx: &Context) -> JsResult<JsObject> {
    if obj.is::<Target>() {
        Ok(obj.clone())
    } else if let Some(set) = obj.downcast_ref::<dom::fonts::Set>() {
        Ok(set.data.clone())
    } else if let Some(signal) = obj.downcast_ref::<abort::Signal>() {
        Ok(signal.data.clone())
    } else if let Some(reader) = obj.downcast_ref::<reader::Reader>() {
        Ok(reader.data.clone())
    } else if let Some(port) = obj.downcast_ref::<messaging::Port>() {
        Ok(port.data.clone())
    } else if obj == &cx.global_object() {
        Ok(cx.get_data::<State>().unwrap().window_data.clone())
    } else {
        Err(invalid("Expected EventTarget"))
    }
}
fn receiver(this: &JsValue, cx: &Context) -> JsResult<JsObject> {
    if this.is_null_or_undefined() {
        return Ok(cx.global_object());
    }
    let o = this
        .as_object()
        .ok_or_else(|| invalid("Expected EventTarget"))?;
    storage(&o, cx)?;
    Ok(o)
}

// EventListenerMap::Add and Remove compare only type, callback identity
// and capture. Preserve the original registration's once and passive flags.
fn listen(this: &JsValue, args: &[JsValue], cx: &mut Context, remove: bool) -> JsResult<JsValue> {
    let obj = receiver(this, cx)?;
    required(args, 1)?;
    let name = args[0].to_string(cx)?;
    let cb = &args[1];
    if !cb.is_null_or_undefined() && !cb.is_object() {
        return Err(invalid("Expected listener object"));
    }
    let options = args.get_or_undefined(2);
    let mut once = false;
    let mut passive = false;
    let mut signal = None;
    let capture = if let Some(dict) = options.as_object() {
        let capture = dict.get(js_string!("capture"), cx)?.to_boolean();
        if !remove {
            once = dict.get(js_string!("once"), cx)?.to_boolean();
            passive = dict.get(js_string!("passive"), cx)?.to_boolean();
            signal = abort::check(dict.get(js_string!("signal"), cx)?)?;
            if signal.as_ref().is_some_and(abort::aborted) {
                return Ok(JsValue::undefined());
            }
        }
        capture
    } else {
        options.to_boolean()
    };
    let finish = !remove && name == "finish";
    if let Some(callback) = cb.as_object() {
        let data = storage(&obj, cx)?;
        let mut target = data.downcast_mut::<Target>().unwrap();
        let existing = target.listeners.iter().position(|l| {
            !l.attribute && l.capture == capture && l.callback == callback && l.name == name
        });
        match (remove, existing) {
            (true, Some(i)) => {
                target.listeners.remove(i);
            }
            (false, None) => {
                target.serial += 1;
                let serial = target.serial;
                target.listeners.push(Listener {
                    name,
                    serial,
                    callback,
                    capture,
                    once,
                    passive,
                    attribute: false,
                    _hook: signal.map(|s| abort::attach(&s, data.clone(), serial)),
                });
            }
            _ => {}
        }
    }
    if finish {
        animations::watch(&obj, cx);
    }
    abort::update_registration(&obj);
    Ok(JsValue::undefined())
}

// JSEventHandlerForContentAttribute::GetListenerObject compiles only
// when the handler is read or invoked. Global lexical bindings declared
// between parsing the element and dispatch are then visible.
#[derive(Trace, Finalize, JsData)]
struct RawHandler(JsString);

fn resolve_handler(data: &JsObject, callback: JsObject, cx: &mut Context) -> Option<JsObject> {
    let Some(raw) = callback.downcast_ref::<RawHandler>() else {
        return Some(callback);
    };
    let source = raw.0.clone();
    drop(raw);
    let constructor = cx.intrinsics().constructors().function().constructor();
    let result = constructor.construct(&[js_string!("event").into(), source.into()], None, cx);
    {
        let mut target = data.downcast_mut::<Target>().unwrap();
        if let Some(i) = target.listeners.iter().position(|l| l.callback == callback) {
            if let Ok(compiled) = &result {
                target.listeners[i].callback = compiled.clone();
            } else {
                target.listeners.remove(i);
            }
        }
    }
    match result {
        Ok(compiled) => Some(compiled),
        Err(error) => {
            crate::report_exception(error, cx);
            None
        }
    }
}

fn set_handler(
    obj: &JsObject,
    name: JsString,
    callback: Option<JsObject>,
    cx: &Context,
) -> JsResult<()> {
    let data = storage(obj, cx)?;
    let mut target = data.downcast_mut::<Target>().unwrap();
    let index = target
        .listeners
        .iter()
        .position(|l| l.attribute && l.name == name);
    match (index, callback) {
        (Some(i), Some(cb)) => target.listeners[i].callback = cb,
        (Some(i), None) => {
            target.listeners.remove(i);
        }
        (None, Some(callback)) => {
            target.serial += 1;
            let serial = target.serial;
            target.listeners.push(Listener {
                name,
                serial,
                callback,
                capture: false,
                once: false,
                passive: false,
                attribute: true,
                _hook: None,
            });
        }
        _ => {}
    }
    drop(target);
    abort::update_registration(obj);
    Ok(())
}

impl Class for Target {
    const NAME: &'static str = "EventTarget";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Ok(Self::default())
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class
            .method(
                js_string!("addEventListener"),
                2,
                NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, false)),
            )
            .method(
                js_string!("removeEventListener"),
                2,
                NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, true)),
            )
            .method(
                js_string!("dispatchEvent"),
                1,
                NativeFunction::from_fn_ptr(|t, a, c| {
                    let obj = receiver(t, c)?;
                    let event = required(a, 0)?
                        .as_object()
                        .filter(|e| e.is::<Event>())
                        .ok_or_else(|| invalid("Expected Event"))?;
                    Ok(dispatch(&obj, &obj, &event, false, c)?.into())
                }),
            );
        Ok(())
    }
}

// FireEventListeners snapshots registration identities, not the callbacks.
// A removed registration cannot be resurrected by adding the same function.
fn invoke(
    current: &JsObject,
    object: &JsObject,
    phase: u8,
    capture: Option<bool>,
    cx: &mut Context,
) {
    let name = {
        let mut e = object.downcast_mut::<Event>().unwrap();
        if e.stopped {
            return;
        }
        e.phase = phase;
        e.current = Some(current.clone());
        e.name.clone()
    };
    // JSEventHandler::InvokeInternal uses the current target. A bubbling
    // ErrorEvent can reach both a one-argument element handler and the
    // five-argument Window handler in the same dispatch.
    let error_args = if name == "error" && current == &cx.global_object() {
        payload::error_args(object)
    } else {
        None
    };
    let data = storage(current, cx).unwrap();
    let ids: Vec<_> = data
        .downcast_ref::<Target>()
        .unwrap()
        .listeners
        .iter()
        .filter(|l| l.name == name && capture.is_none_or(|c| l.capture == c))
        .map(|l| l.serial)
        .collect();
    let args = [JsValue::from(object.clone())];
    for serial in ids {
        if object.downcast_ref::<Event>().unwrap().immediate {
            break;
        }
        let (callback, passive, attribute) = {
            let mut target = data.downcast_mut::<Target>().unwrap();
            let Ok(i) = target.listeners.binary_search_by_key(&serial, |l| l.serial) else {
                continue;
            };
            let l = &target.listeners[i];
            let flags = (l.callback.clone(), l.passive, l.attribute);
            if l.once {
                target.listeners.remove(i);
            }
            flags
        };
        let callback = if attribute {
            let Some(f) = resolve_handler(&data, callback, cx) else {
                continue;
            };
            f
        } else {
            callback
        };
        object.downcast_mut::<Event>().unwrap().passive = passive;
        let previous = cx
            .host_defined_mut()
            .get_mut::<State>()
            .unwrap()
            .active
            .replace(object.clone());
        let result = if callback.is_callable() {
            let params = if attribute {
                error_args.as_deref().unwrap_or(&args)
            } else {
                &args
            };
            callback.call(&current.clone().into(), params, cx)
        } else {
            callback.get(js_string!("handleEvent"), cx).and_then(|f| {
                f.as_callable()
                    .ok_or_else(|| invalid("Missing handleEvent"))?
                    .call(&callback.clone().into(), &args, cx)
            })
        };
        match result {
            Err(e) => crate::report_exception(e, cx),
            Ok(v) if attribute && v.as_boolean() == Some(error_args.is_some()) => {
                object.downcast_mut::<Event>().unwrap().prevent();
            }
            _ => {}
        }
        cx.host_defined_mut().get_mut::<State>().unwrap().active = previous;
        object.downcast_mut::<Event>().unwrap().passive = false;
    }
}

// EventDispatcher freezes the ancestry before the first callback. Each node
// gets a fresh listener snapshot on the return (bubbling) pass.
fn dispatch(
    receiver: &JsObject,
    target: &JsObject,
    object: &JsObject,
    trusted: bool,
    cx: &mut Context,
) -> JsResult<bool> {
    let (bubbles, load) = {
        let e = object.downcast_ref::<Event>().unwrap();
        if !e.initialized || e.phase != 0 {
            drop(e);
            return Err(event::exception("InvalidStateError", cx)?);
        }
        (e.bubbles, e.name == js_string!("load"))
    };
    let mut path = vec![receiver.clone()];
    let node = receiver
        .downcast_ref::<Target>()
        .is_some_and(|data| data.dom.is_some());
    let mut clear_target = false;
    // Freeze targets, slot crossings and closed intervals before callbacks.
    // A distributed child enters a slot's tree and exits at its host with
    // its original target, even for a non-composed event.
    let related = payload::related(&object.downcast_ref::<Event>().unwrap());
    let mut scopes = vec![(
        0usize,
        related.as_ref().map(|r| dom::shadow::retarget(r, receiver)),
    )];
    let mut closed = vec![];
    if node {
        let crosses = {
            let e = object.downcast_ref::<Event>().unwrap();
            e.composed && !(trusted && payload::local_submit(&e))
        };
        let mut adjusted = 0;
        let mut slots = Vec::new();
        loop {
            let last = path.last().unwrap();
            let Some(data) = last.downcast_ref::<Target>() else {
                break;
            };
            if data.dom.is_none() {
                break;
            }
            let parent = data.parent.clone();
            drop(data);
            let next = if let Some(slot) = dom::slots::assigned_slot(last, false) {
                slots.push(path.len());
                slot
            } else if let Some(parent) = parent {
                parent
            } else if let Some(shadow) = dom::shadow::info(last) {
                let start = slots.pop();
                if shadow.closed {
                    closed.push((start.unwrap_or(0), path.len()))
                }
                if start.is_none() {
                    if !crosses {
                        clear_target = true;
                        break;
                    }
                    adjusted = path.len();
                }
                shadow.host.clone()
            } else {
                break;
            };
            if load && next == cx.global_object() {
                break;
            }
            let relative = related.as_ref().map(|r| dom::shadow::retarget(r, &next));
            let target_node = if adjusted == path.len() {
                &next
            } else {
                &path[adjusted]
            };
            if relative.as_ref() == Some(target_node) && related.as_ref() != Some(receiver) {
                clear_target = true;
                break;
            }
            path.push(next);
            scopes.push((adjusted, relative));
        }
    }
    {
        let mut e = object.downcast_mut::<Event>().unwrap();
        e.trusted = trusted;
        e.target = Some(target.clone());
        e.path = path.clone();
        e.closed_ranges = closed;
    }
    let activation = if node && payload::is_click(&object.downcast_ref::<Event>().unwrap()) {
        path.iter()
            .take(if bubbles { path.len() } else { 1 })
            .find_map(|o| dom::before_click(o).map(|state| (o.clone(), state)))
    } else {
        None
    };
    if node {
        let visit = |index: usize, capture: bool, cx: &mut Context| {
            let (adjusted, ref relative) = scopes[index];
            let at_target = adjusted == index;
            if !capture && !bubbles && !at_target {
                return;
            }
            {
                let mut e = object.downcast_mut::<Event>().unwrap();
                e.target = Some(
                    if adjusted == 0 {
                        target
                    } else {
                        &path[adjusted]
                    }
                    .clone(),
                );
                e.path_index = index;
                payload::set_related(&mut e, relative.clone());
            }
            let phase = if at_target {
                2
            } else if capture {
                1
            } else {
                3
            };
            invoke(&path[index], object, phase, Some(capture), cx);
        };
        for i in (0..path.len()).rev() {
            visit(i, true, cx);
        }
        for i in 0..path.len() {
            visit(i, false, cx);
        }
    } else {
        invoke(receiver, object, 2, None, cx);
    }
    let mut e = object.downcast_mut::<Event>().unwrap();
    e.current = None;
    e.phase = 0;
    e.path.clear();
    e.closed_ranges.clear();
    e.path_index = 0;
    payload::set_related(
        &mut e,
        if clear_target {
            None
        } else {
            scopes.last().and_then(|s| s.1.clone())
        },
    );
    if clear_target {
        e.target = None
    } else if let Some(&(index, _)) = scopes.last()
        && index != 0
    {
        e.target = Some(path[index].clone());
    }
    e.stopped = false;
    e.immediate = false;
    let allowed = !e.canceled;
    drop(e);
    if let Some((control, a)) = activation {
        a.finish(&control, allowed, trusted, cx)?
    }
    Ok(allowed)
}

pub fn emit(target: &JsObject, receiver: &JsObject, name: &str, cx: &mut Context) -> JsResult<()> {
    let mut e = Event::new(JsString::from(name), cx);
    e.bubbles = matches!(
        name,
        "DOMContentLoaded" | "visibilitychange" | "webkitvisibilitychange"
    );
    let object = Event::from_data(e, cx)?;
    dispatch(receiver, target, &object, true, cx)?;
    Ok(())
}

// Boa does not always expose a source position. Use the parser's line
// when the script has one nonblank line, and zero for unknown positions.
pub fn source_line(source: &str, first: u32) -> u32 {
    if first == 0 {
        return 0;
    }
    let mut lines = source
        .lines()
        .enumerate()
        .filter(|(_, s)| !s.trim().is_empty());
    match (lines.next(), lines.next()) {
        (Some((i, _)), None) => first.saturating_add(i as u32),
        _ => 0,
    }
}

pub fn click(node: &JsObject, trusted: bool, cx: &mut Context) -> JsResult<bool> {
    if dom::disabled_click(node) {
        return Ok(false);
    }
    let object = payload::mouse_click(cx)?;
    dispatch(node, node, &object, trusted, cx)
}

const EFFECTS: [&str; 8] = [
    "animationstart",
    "animationiteration",
    "animationend",
    "animationcancel",
    "transitionrun",
    "transitionstart",
    "transitionend",
    "transitioncancel",
];

pub fn listens_for_effects(obj: &JsObject, cx: &Context) -> bool {
    let Ok(data) = storage(obj, cx) else {
        return false;
    };
    // A retained object from getAnimations must track playState even
    // when there are no callbacks registered for CSS events.
    let target = data.downcast_ref::<Target>().unwrap();
    !target.effects.is_empty()
        || target
            .listeners
            .iter()
            .any(|l| EFFECTS.iter().any(|&name| l.name == name))
}

pub fn effect(
    node: &JsObject,
    name: &str,
    key: &str,
    elapsed: f64,
    pseudo: &str,
    cx: &mut Context,
) -> JsResult<()> {
    if !EFFECTS.contains(&name) || !elapsed.is_finite() {
        return Err(invalid("Invalid CSS event"));
    }
    if name.starts_with("animation") && pseudo.is_empty() && animations::retired(node, key, name) {
        return Ok(());
    }
    let animation = animations::for_event(node, name, key, pseudo, cx)?;
    // Script-generated effects have no corresponding CSS animation event.
    if animation
        .downcast_ref::<Target>()
        .unwrap()
        .effect
        .as_ref()
        .is_some_and(animations::Info::scripted)
    {
        return Ok(());
    }
    let event = payload::effect(name, key, elapsed, pseudo, animation, cx)?;
    dispatch(node, node, &event, true, cx)?;
    Ok(())
}

pub fn listens(obj: &JsObject, cx: &Context) -> bool {
    let data = storage(obj, cx).unwrap();
    data.downcast_ref::<Target>()
        .unwrap()
        .listeners
        .iter()
        .any(|l| l.name == js_string!("click"))
}

pub(crate) fn take_form_get(cx: &mut Context) -> Option<(String, String)> {
    cx.host_defined_mut()
        .get_mut::<State>()
        .unwrap()
        .form_get
        .take()
}
