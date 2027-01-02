// DOM bindings for the browser's document snapshot. See upstream/NOTICES.
use super::*;

fn handlers(proto: &JsObject, cx: &mut Context) -> JsResult<()> {
    for name in EFFECTS {
        handler(proto, name, cx)?;
    }
    for name in [
        "click",
        "load",
        "error",
        "resize",
        "visibilitychange",
        "readystatechange",
        "change",
        "input",
        "submit",
        "formdata",
        "slotchange",
        "invalid",
        "reset",
        "focus",
        "blur",
    ] {
        handler(proto, name, cx)?;
    }
    Ok(())
}
pub(super) fn handler(proto: &JsObject, name: &'static str, cx: &mut Context) -> JsResult<()> {
    let getter = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(move |this, _, cx| {
            let data = storage(&receiver(this, cx)?, cx)?;
            let callback = data
                .downcast_ref::<Target>()
                .unwrap()
                .listeners
                .iter()
                .find(|l| l.attribute && l.name == name)
                .map(|l| l.callback.clone());
            Ok(nullable(
                callback.and_then(|cb| resolve_handler(&data, cb, cx)),
            ))
        }),
    )
    .build();
    let setter = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(move |this, args, cx| {
            let obj = receiver(this, cx)?;
            set_handler(
                &obj,
                JsString::from(name),
                args.get_or_undefined(0).as_callable(),
                cx,
            )?;
            if name == "finish" {
                animations::watch(&obj, cx);
            }
            if matches!(name, "message" | "messageerror") && obj.is::<messaging::Port>() {
                messaging::start(obj, cx);
            }
            Ok(JsValue::undefined())
        }),
    )
    .length(1)
    .build();
    proto.define_property_or_throw(
        JsString::from(format!("on{name}")),
        PropertyDescriptor::builder()
            .get(getter)
            .set(setter)
            .enumerable(true)
            .configurable(true),
        cx,
    )?;
    Ok(())
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Target>()?;
    abort::install(cx)?;
    cx.register_global_class::<Event>()?;
    cx.register_global_class::<event::Custom>()?;
    let custom = cx.get_global_class::<event::Custom>().unwrap();
    let event = cx.get_global_class::<Event>().unwrap();
    custom.prototype().set_prototype(Some(event.prototype()));
    custom
        .constructor()
        .set_prototype(Some(event.constructor()));
    exception::install(cx)?;
    binary_strings::install(cx)?;
    bitmap::install(cx)?;
    messaging::install(cx)?;
    payload::install(cx)?;
    animations::install(cx)?;
    cx.register_global_builtin_callable(
        js_string!("reportError"),
        1,
        NativeFunction::from_fn_ptr(reporting::report_value),
    )?;
    reader::install(cx)?;
    let base = cx.get_global_class::<Target>().unwrap().prototype();
    let host = JsObject::with_object_proto(cx.intrinsics());
    host.set_prototype(Some(base));
    handlers(&host, cx)?;
    handler(&host, "unhandledrejection", cx)?;
    handler(&host, "rejectionhandled", cx)?;
    cx.insert_data(rejections::Tracker::default());
    cx.global_object().set_prototype(Some(host.clone()));
    let active = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|_, _, cx| {
            Ok(cx
                .get_data::<State>()
                .unwrap()
                .active
                .clone()
                .map(Into::into)
                .unwrap_or_else(JsValue::undefined))
        }),
    )
    .build();
    let replace = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|_, args, cx| {
            cx.global_object().create_data_property_or_throw(
                js_string!("event"),
                args.get_or_undefined(0).clone(),
                cx,
            )?;
            Ok(JsValue::undefined())
        }),
    )
    .length(1)
    .build();
    cx.global_object().define_property_or_throw(
        js_string!("event"),
        PropertyDescriptor::builder()
            .get(active)
            .set(replace)
            .enumerable(true)
            .configurable(true),
        cx,
    )?;
    let prototypes = dom::install(host, cx)?;
    prototypes.element.define_property_or_throw(
        js_string!("click"),
        PropertyDescriptor::builder()
            .value(
                FunctionObjectBuilder::new(
                    cx.realm(),
                    NativeFunction::from_fn_ptr(|t, _, cx| {
                        let node = t
                            .as_object()
                            .filter(|o| o.is::<Target>())
                            .ok_or_else(|| invalid("Expected element"))?;
                        if !node.downcast_ref::<Target>().unwrap().clicking
                            && !node.get(js_string!("disabled"), cx)?.to_boolean()
                        {
                            node.downcast_mut::<Target>().unwrap().clicking = true;
                            let result = click(&node, false, cx);
                            node.downcast_mut::<Target>().unwrap().clicking = false;
                            result?;
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .build(),
            )
            .enumerable(true)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    let window_data = Target::from_data(Target::default(), cx)?;
    cx.insert_data(State {
        window_data,
        prototypes,
        trusted: event::getter("isTrusted", cx),
        active: None,
        reporting: false,
        form_get: None,
    });
    Ok(())
}
