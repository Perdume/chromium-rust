// Blink core/dom/abort_controller.cc and abort_signal.cc. See upstream/NOTICES.
use super::*;
use boa_gc::{Gc, WeakGc};

// A listener keeps its abort algorithm alive. A signal must not keep the
// listener or target alive after removeEventListener or a once callback.
#[derive(Trace, Finalize)]
pub(super) struct Hook {
    data: JsObject,
    serial: u64,
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct Signal {
    pub data: JsObject,
    reason: JsValue,
    hooks: Vec<WeakGc<Hook>>,
    algorithms: Vec<JsObject>,
    // Request signals share the original source. A weak registration avoids
    // retaining every discarded clone for the lifetime of its controller.
    source: Option<JsObject>,
    registration: Option<Gc<JsObject>>,
    dependents: Vec<WeakGc<JsObject>>,
    observed: Vec<JsObject>,
}

pub(crate) fn check(value: JsValue) -> JsResult<Option<JsObject>> {
    if value.is_undefined() {
        return Ok(None);
    }
    value
        .as_object()
        .filter(|o| o.is::<Signal>())
        .map(Some)
        .ok_or_else(|| invalid("Expected AbortSignal"))
}

pub(super) fn aborted(obj: &JsObject) -> bool {
    !obj.downcast_ref::<Signal>().unwrap().reason.is_undefined()
}

pub(super) fn attach(signal: &JsObject, data: JsObject, serial: u64) -> Gc<Hook> {
    let hook = Gc::new(Hook { data, serial });
    let mut signal = signal.downcast_mut::<Signal>().unwrap();
    if signal.hooks.len() >= 32 && signal.hooks.len() == signal.hooks.capacity() {
        signal.hooks.retain(WeakGc::is_upgradable);
    }
    signal.hooks.push(WeakGc::new(&hook));
    hook
}

fn reason(arg: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if arg.is_undefined() {
        exception::with_message("AbortError", Some("signal is aborted without reason"), cx)?
            .into_opaque(cx)
    } else {
        Ok(arg.clone())
    }
}

pub(crate) fn new_signal(reason: JsValue, cx: &mut Context) -> JsResult<JsObject> {
    let data = Target::from_data(Target::default(), cx)?;
    Signal::from_data(
        Signal {
            data,
            reason,
            hooks: Vec::new(),
            algorithms: Vec::new(),
            source: None,
            registration: None,
            dependents: Vec::new(),
            observed: Vec::new(),
        },
        cx,
    )
}

fn get(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Signal>())
        .ok_or_else(|| invalid("Expected AbortSignal"))
}

impl Class for Signal {
    const NAME: &'static str = "AbortSignal";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let mut getter = |f| {
            FunctionObjectBuilder::new(class.context().realm(), NativeFunction::from_fn_ptr(f))
                .build()
        };
        let why = getter(|t, _, _| Ok(get(t)?.downcast_ref::<Signal>().unwrap().reason.clone()));
        let status = getter(|t, _, _| Ok(aborted(&get(t)?).into()));
        class
            .accessor(js_string!("aborted"), Some(status), None, ACCESS)
            .accessor(js_string!("reason"), Some(why), None, ACCESS)
            .method(
                js_string!("throwIfAborted"),
                0,
                NativeFunction::from_fn_ptr(|t, _, _| {
                    let obj = get(t)?;
                    if aborted(&obj) {
                        return Err(JsError::from_opaque(
                            obj.downcast_ref::<Signal>().unwrap().reason.clone(),
                        ));
                    }
                    Ok(JsValue::undefined())
                }),
            )
            .static_method(
                js_string!("abort"),
                0,
                NativeFunction::from_fn_ptr(|_, args, cx| {
                    Ok(new_signal(reason(args.get_or_undefined(0), cx)?, cx)?.into())
                }),
            );
        Ok(())
    }
}

#[derive(Trace, Finalize, JsData)]
struct Controller {
    signal: JsObject,
}

fn signal(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .and_then(|o| o.downcast_ref::<Controller>().map(|c| c.signal.clone()))
        .ok_or_else(|| invalid("Expected AbortController"))
}

impl Class for Controller {
    const NAME: &'static str = "AbortController";
    fn data_constructor(_: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        Ok(Self {
            signal: new_signal(JsValue::undefined(), cx)?,
        })
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|t, _, _| Ok(signal(t)?.into())),
        )
        .build();
        class
            .accessor(js_string!("signal"), Some(getter), None, ACCESS)
            .method(
                js_string!("abort"),
                0,
                NativeFunction::from_fn_ptr(|t, args, cx| {
                    let obj = signal(t)?;
                    signal_abort(&obj, args.get_or_undefined(0), cx)?;
                    Ok(JsValue::undefined())
                }),
            );
        Ok(())
    }
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Controller>()?;
    cx.register_global_class::<Signal>()?;
    let signal = cx.get_global_class::<Signal>().unwrap();
    let target = cx.get_global_class::<Target>().unwrap();
    signal.prototype().set_prototype(Some(target.prototype()));
    signal
        .constructor()
        .set_prototype(Some(target.constructor()));
    handler(&signal.prototype(), "abort", cx)
}

// A discarded Request can still have a live signal listener. Keep a
// dependent alive while its abort event or a native cancellation is observed.
pub(super) fn update_registration(obj: &JsObject) {
    let Some(child) = obj.downcast_ref::<Signal>() else {
        return;
    };
    let Some(source) = &child.source else { return };
    let observed = !child.algorithms.is_empty()
        || child
            .data
            .downcast_ref::<Target>()
            .unwrap()
            .listeners
            .iter()
            .any(|l| l.name == js_string!("abort"));
    let mut parent = source.downcast_mut::<Signal>().unwrap();
    if observed {
        if !parent.observed.contains(obj) {
            parent.observed.push(obj.clone());
        }
    } else {
        parent.observed.retain(|item| item != obj);
    }
}

pub(crate) fn follow(parent: Option<&JsObject>, cx: &mut Context) -> JsResult<JsObject> {
    let Some(parent) = parent else {
        return new_signal(JsValue::undefined(), cx);
    };
    let (why, source) = {
        let signal = parent.downcast_ref::<Signal>().unwrap();
        (
            signal.reason.clone(),
            signal.source.clone().unwrap_or_else(|| parent.clone()),
        )
    };
    let child = new_signal(why.clone(), cx)?;
    if why.is_undefined() {
        let registration = Gc::new(child.clone());
        {
            let mut root = source.downcast_mut::<Signal>().unwrap();
            if root.dependents.len() >= 32 && root.dependents.len() == root.dependents.capacity() {
                root.dependents.retain(WeakGc::is_upgradable);
            }
            root.dependents.push(WeakGc::new(&registration));
        }
        let mut signal = child.downcast_mut::<Signal>().unwrap();
        signal.source = Some(source);
        signal.registration = Some(registration);
    }
    Ok(child)
}

pub(crate) fn signal_abort(obj: &JsObject, value: &JsValue, cx: &mut Context) -> JsResult<()> {
    if aborted(obj) {
        return Ok(());
    }
    let why = reason(value, cx)?;
    let mut targets = vec![obj.clone()];
    let pending = std::mem::take(&mut obj.downcast_mut::<Signal>().unwrap().dependents);
    targets.extend(
        pending
            .iter()
            .filter_map(WeakGc::upgrade)
            .map(|signal| (*signal).clone()),
    );
    // Commit all dependent reasons before the source's abort listeners run.
    for target in &targets {
        let mut signal = target.downcast_mut::<Signal>().unwrap();
        signal.reason = why.clone();
        signal.source = None;
        signal.registration = None;
        signal.observed.clear();
    }
    for obj in &targets {
        let (hooks, algorithms) = {
            let mut signal = obj.downcast_mut::<Signal>().unwrap();
            (
                std::mem::take(&mut signal.hooks),
                std::mem::take(&mut signal.algorithms),
            )
        };
        // SignalAbort commits the reason, runs every removal,
        // then fires the abort event. Reentrant abort is inert.
        for hook in hooks.iter().filter_map(WeakGc::upgrade) {
            hook.data
                .downcast_mut::<Target>()
                .unwrap()
                .listeners
                .retain(|l| l.serial != hook.serial);
        }
        for action in algorithms {
            action.call(&JsValue::undefined(), std::slice::from_ref(&why), cx)?;
        }
        emit(obj, obj, "abort", cx)?;
    }
    Ok(())
}

// Pipe cancellation runs before user abort listeners. A finished pipe removes
// its action to avoid retaining either stream for the lifetime of the signal.
pub(crate) fn add_algorithm(signal: &JsObject, callback: JsObject) -> Option<JsValue> {
    let mut data = signal.downcast_mut::<Signal>().unwrap();
    if !data.reason.is_undefined() {
        return Some(data.reason.clone());
    }
    data.algorithms.push(callback);
    drop(data);
    update_registration(signal);
    None
}
pub(crate) fn remove_algorithm(signal: &JsObject, callback: &JsObject) {
    signal
        .downcast_mut::<Signal>()
        .unwrap()
        .algorithms
        .retain(|f| f != callback);
    update_registration(signal);
}
