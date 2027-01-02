// Blink core/html/custom/{custom_element,custom_element_registry}.cc and
// bindings/core/v8/script_custom_element_definition_builder.cc.
use super::*;
use boa_engine::{JsSymbol, builtins::promise::ResolvingFunctions, object::builtins::JsPromise};
use boa_gc::{Gc, GcRefCell};
use std::collections::BTreeMap;
mod construction;
mod reactions;
pub(super) use construction::{construct, create, upgrade_tree};
pub(super) use reactions::{attribute, changes, inserted};

#[derive(Default, Trace, Finalize, JsData)]
struct Registry {
    definitions: BTreeMap<JsString, Gc<Definition>>,
    waiting: BTreeMap<JsString, (JsPromise, ResolvingFunctions)>,
    running: bool,
}

struct WindowRegistry {
    registry: JsObject,
    html: JsObject,
    unknown: JsObject,
}

#[derive(Trace, Finalize)]
pub(in crate::events::dom) struct Definition {
    name: JsString,
    local: JsString,
    constructor: JsObject,
    connected: Option<JsObject>,
    disconnected: Option<JsObject>,
    moved: Option<JsObject>,
    adopted: Option<JsObject>,
    changed: Option<JsObject>,
    observed: Vec<JsString>,
    disabled: Vec<JsString>,
    form_callbacks: Vec<Option<JsObject>>,
    stack: GcRefCell<Vec<Option<JsObject>>>,
}

fn valid(name: &JsString) -> bool {
    shadow::custom_name(&name.to_std_string_lossy())
}
pub(super) fn active(cx: &Context) -> bool {
    cx.get_data::<WindowRegistry>().is_some_and(|w| {
        !w.registry
            .downcast_ref::<Registry>()
            .unwrap()
            .definitions
            .is_empty()
    })
}
pub(super) fn defined(o: &JsObject) -> bool {
    get(o, |n| {
        n.custom.is_some() || !n.html() || (!valid(&n.local_name()) && n.is_value.is_none())
    })
}
pub(super) fn shadow_disabled(o: &JsObject) -> bool {
    get(o, |n| {
        n.custom
            .as_ref()
            .is_some_and(|def| def.disabled.iter().any(|s| s == "shadow"))
    })
}
fn callback(proto: &JsObject, key: &str, cx: &mut Context) -> JsResult<Option<JsObject>> {
    let v = proto.get(JsString::from(key), cx)?;
    if v.is_undefined() {
        return Ok(None);
    }
    v.as_callable()
        .map(Some)
        .ok_or_else(|| invalid("Expected lifecycle callback"))
}
fn strings(obj: &JsObject, key: &str, cx: &mut Context) -> JsResult<Vec<JsString>> {
    let v = obj.get(JsString::from(key), cx)?;
    if v.is_undefined() {
        return Ok(Vec::new());
    }
    let method = v
        .as_object()
        .ok_or_else(|| invalid("Expected sequence"))?
        .get(JsSymbol::iterator(), cx)?;
    crate::sequence::sequence(&v, &method, cx, |s, cx| s.to_string(cx))
}
fn definition(
    name: JsString,
    local: JsString,
    constructor: JsObject,
    cx: &mut Context,
) -> JsResult<Gc<Definition>> {
    let proto = constructor
        .get(js_string!("prototype"), cx)?
        .as_object()
        .ok_or_else(|| invalid("Invalid custom element prototype"))?;
    let connected = callback(&proto, "connectedCallback", cx)?;
    let disconnected = callback(&proto, "disconnectedCallback", cx)?;
    let moved = callback(&proto, "connectedMoveCallback", cx)?;
    let adopted = callback(&proto, "adoptedCallback", cx)?;
    let changed = callback(&proto, "attributeChangedCallback", cx)?;
    let observed = if changed.is_some() {
        strings(&constructor, "observedAttributes", cx)?
    } else {
        vec![]
    };
    let disabled = strings(&constructor, "disabledFeatures", cx)?;
    let mut form_callbacks = Vec::new();
    if constructor
        .get(js_string!("formAssociated"), cx)?
        .to_boolean()
    {
        for name in [
            "formAssociatedCallback",
            "formResetCallback",
            "formDisabledCallback",
            "formStateRestoreCallback",
        ] {
            form_callbacks.push(callback(&proto, name, cx)?);
        }
    }
    Ok(Gc::new(Definition {
        name,
        local,
        constructor,
        connected,
        disconnected,
        moved,
        adopted,
        changed,
        observed,
        disabled,
        form_callbacks,
        stack: GcRefCell::new(vec![]),
    }))
}
fn lookup(reg: &JsObject, name: &JsString) -> Option<Gc<Definition>> {
    reg.downcast_ref::<Registry>()?
        .definitions
        .get(name)
        .cloned()
}
fn by_constructor(reg: &JsObject, ctor: &JsObject) -> Option<Gc<Definition>> {
    reg.downcast_ref::<Registry>()?
        .definitions
        .values()
        .find(|d| d.constructor == *ctor)
        .cloned()
}
fn global(cx: &Context) -> JsObject {
    cx.get_data::<WindowRegistry>().unwrap().registry.clone()
}
fn document_object(cx: &mut Context) -> JsResult<JsObject> {
    cx.global_object()
        .get(js_string!("document"), cx)?
        .as_object()
        .ok_or_else(|| invalid("Missing document"))
}
fn registry(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|r| r.is::<Registry>())
        .ok_or_else(|| invalid("Expected CustomElementRegistry"))
}
fn constructor(v: &JsValue) -> JsResult<JsObject> {
    v.as_constructor()
        .ok_or_else(|| invalid("Expected a constructor"))
}
fn define(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let reg = registry(this)?;
    let name = required(args, 0)?.to_string(cx)?;
    let ctor = constructor(required(args, 1)?)?;
    let extension = if let Some(options) = args.get(2).filter(|v| !v.is_null_or_undefined()) {
        let v = options
            .as_object()
            .ok_or_else(|| invalid("Expected element definition options"))?
            .get(js_string!("extends"), cx)?;
        if v.is_undefined() {
            None
        } else {
            Some(v.to_string(cx)?)
        }
    } else {
        None
    };
    if !valid(&name) {
        return Err(exception::create("SyntaxError", cx)?);
    }
    if lookup(&reg, &name).is_some()
        || by_constructor(&reg, &ctor).is_some()
        || reg.downcast_ref::<Registry>().unwrap().running
    {
        return Err(exception::create("NotSupportedError", cx)?);
    }
    let local = if let Some(tag) = extension {
        if construction::interface(&tag).is_none() || reg != global(cx) {
            return Err(exception::create("NotSupportedError", cx)?);
        }
        tag
    } else {
        name.clone()
    };
    // Do not borrow the registry across JS getters: these can define or
    // query elements recursively, throw, or schedule whenDefined promises.
    reg.downcast_mut::<Registry>().unwrap().running = true;
    let result = definition(name.clone(), local, ctor.clone(), cx);
    reg.downcast_mut::<Registry>().unwrap().running = false;
    let def = result?;
    let pending = {
        let mut registry = reg.downcast_mut::<Registry>().unwrap();
        registry.definitions.insert(name.clone(), def.clone());
        registry.waiting.remove(&name)
    };
    if let Some((_, callbacks)) = pending {
        callbacks
            .resolve
            .call(&JsValue::undefined(), &[ctor.into()], cx)?;
    }
    if reg == global(cx) {
        let doc = document_object(cx)?;
        construction::upgrade_matching(&doc, &def, cx);
    }
    Ok(JsValue::undefined())
}
fn when_defined(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let reg = registry(this)?;
    let name = required(args, 0)?.to_string(cx)?;
    if !valid(&name) {
        return Err(exception::create("SyntaxError", cx)?);
    }
    if let Some(d) = lookup(&reg, &name) {
        return Ok(JsPromise::resolve(d.constructor.clone(), cx)?.into());
    }
    if let Some((p, _)) = reg.downcast_ref::<Registry>().unwrap().waiting.get(&name) {
        return Ok(p.clone().into());
    }
    let (promise, callbacks) = JsPromise::new_pending(cx);
    reg.downcast_mut::<Registry>()
        .unwrap()
        .waiting
        .insert(name, (promise.clone(), callbacks));
    Ok(promise.into())
}

impl Class for Registry {
    const NAME: &'static str = "CustomElementRegistry";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Ok(Self::default())
    }
    fn init(c: &mut ClassBuilder<'_>) -> JsResult<()> {
        c.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        c.method(js_string!("define"), 2, NativeFunction::from_fn_ptr(define));
        c.method(
            js_string!("get"),
            1,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let r = registry(this)?;
                let name = required(args, 0)?.to_string(cx)?;
                Ok(lookup(&r, &name)
                    .map_or_else(JsValue::undefined, |d| d.constructor.clone().into()))
            }),
        );
        c.method(
            js_string!("getName"),
            1,
            NativeFunction::from_fn_ptr(|this, args, _| {
                let r = registry(this)?;
                let ctor = constructor(required(args, 0)?)?;
                Ok(by_constructor(&r, &ctor).map_or_else(JsValue::null, |d| d.name.clone().into()))
            }),
        );
        c.method(
            js_string!("whenDefined"),
            1,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                when_defined(this, args, cx)
                    .or_else(|error| Ok(JsPromise::reject(error, cx)?.into()))
            }),
        );
        c.method(
            js_string!("upgrade"),
            1,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let reg = registry(this)?;
                let root = node(required(args, 0)?)?;
                if reg == global(cx) {
                    upgrade_tree(&root, cx)
                }
                Ok(JsValue::undefined())
            }),
        );
        Ok(())
    }
}
pub(super) fn install(html: &JsObject, cx: &mut Context) -> JsResult<()> {
    let unknown = prototype("HTMLUnknownElement", 255, html, cx)?;
    let ctor = html
        .get(js_string!("constructor"), cx)?
        .as_object()
        .unwrap();
    cx.register_global_class::<Registry>()?;
    let registry = Registry::from_data(Registry::default(), cx)?;
    cx.register_global_property(js_string!("customElements"), registry.clone(), ACCESS)?;
    cx.insert_data(WindowRegistry {
        registry,
        html: ctor,
        unknown,
    });
    Ok(())
}
pub(super) fn adopted(o: &JsObject, old: &JsObject, new: &JsObject, cx: &mut Context) {
    if !active(cx) {
        return;
    }
    for item in construction::tree(o) {
        if let Some(d) = get(&item, |n| n.custom.clone()) {
            reactions::call(
                &item,
                &d.adopted,
                &[old.clone().into(), new.clone().into()],
                cx,
            )
        }
    }
}
