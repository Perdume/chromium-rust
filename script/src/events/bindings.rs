// DOM bindings for the browser's document snapshot. See upstream/NOTICES.
use super::*;

fn handlers(proto: &JsObject, cx: &mut Context) -> JsResult<()> {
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
            Ok(nullable(callback))
        }),
    )
    .build();
    let setter = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(move |this, args, cx| {
            set_handler(
                &receiver(this, cx)?,
                JsString::from(name),
                args.get_or_undefined(0).as_callable(),
                cx,
            )?;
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
    let mut builder = boa_engine::object::ConstructorBuilder::new(
        cx,
        NativeFunction::from_fn_ptr(|new_target, args, cx| {
            if new_target.is_undefined() {
                return Err(invalid("Expected new DOMException"));
            }
            let text = |i, cx: &mut Context, default: &str| -> JsResult<JsString> {
                if args.get_or_undefined(i).is_undefined() {
                    Ok(JsString::from(default))
                } else {
                    args[i].to_string(cx)
                }
            };
            let message = text(0, cx, "")?;
            let name = text(1, cx, "Error")?;
            let code = match name.to_std_string_escaped().as_str() {
                "HierarchyRequestError" => 3,
                "InvalidCharacterError" => 5,
                "NotFoundError" => 8,
                "AbortError" => 20,
                "InvalidStateError" => 11,
                "NotSupportedError" => 9,
                _ => 0,
            };
            let obj = JsObject::with_object_proto(cx.intrinsics());
            obj.set_prototype(Some(
                cx.get_data::<State>().unwrap().exception_proto.clone(),
            ));
            obj.create_data_property_or_throw(js_string!("message"), message, cx)?;
            obj.create_data_property_or_throw(js_string!("name"), name, cx)?;
            obj.create_data_property_or_throw(js_string!("code"), code, cx)?;
            Ok(obj.into())
        }),
    );
    builder
        .name("DOMException")
        .static_property(
            js_string!("HIERARCHY_REQUEST_ERR"),
            3,
            Attribute::ENUMERABLE,
        )
        .static_property(js_string!("NOT_FOUND_ERR"), 8, Attribute::ENUMERABLE)
        .static_property(js_string!("INVALID_STATE_ERR"), 11, Attribute::ENUMERABLE)
        .static_property(js_string!("NOT_SUPPORTED_ERR"), 9, Attribute::ENUMERABLE);
    let exception = builder.build();
    exception
        .prototype()
        .set_prototype(Some(cx.intrinsics().constructors().error().prototype()));
    cx.register_global_property(
        js_string!("DOMException"),
        exception.constructor(),
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )?;
    let base = cx.get_global_class::<Target>().unwrap().prototype();
    let host = JsObject::with_object_proto(cx.intrinsics());
    host.set_prototype(Some(base));
    handlers(&host, cx)?;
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
        exception_proto: exception.prototype(),
        active: None,
        reporting: false,
    });
    Ok(())
}
