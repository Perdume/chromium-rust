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
    let parent = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|t, _, _| {
            let obj = t
                .as_object()
                .filter(|o| o.is::<Target>())
                .ok_or_else(|| invalid("Expected element"))?;
            let target = obj.downcast_ref::<Target>().unwrap();
            Ok(nullable(target.parent.clone()))
        }),
    )
    .build();
    let element_proto = ObjectInitializer::new(cx)
        .accessor(js_string!("parentNode"), Some(parent), None, ACCESS)
        .function(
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
            js_string!("click"),
            0,
        )
        .build();
    element_proto.set_prototype(Some(host));
    let window_data = Target::from_data(Target::default(), cx)?;
    cx.insert_data(State {
        window_data,
        element_proto,
        trusted: event::getter("isTrusted", cx),
        exception_proto: exception.prototype(),
        active: None,
        reporting: false,
    });
    Ok(())
}

pub fn document(cx: &mut Context) -> ObjectInitializer<'_> {
    let data = Target {
        node: true,
        parent: Some(cx.global_object()),
        listeners: Vec::new(),
        serial: 0,
        clicking: false,
    };
    let proto = cx.global_object().prototype().unwrap();
    let mut builder = ObjectInitializer::with_native_data_and_proto(data, proto, cx);
    builder
        .function(
            NativeFunction::from_fn_ptr(event::create),
            js_string!("createEvent"),
            1,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, cx| {
                let name = required(args, 0)?
                    .to_string(cx)?
                    .to_std_string_escaped()
                    .to_ascii_uppercase();
                let obj = element(cx);
                obj.create_data_property_or_throw(
                    js_string!("tagName"),
                    JsString::from(name.clone()),
                    cx,
                )?;
                obj.create_data_property_or_throw(
                    js_string!("nodeName"),
                    JsString::from(name),
                    cx,
                )?;
                Ok(obj.into())
            }),
            js_string!("createElement"),
            1,
        );
    // Detached node factories provide independent event targets. They do
    // not mutate the browser's rendered document.
    for (method, length, name, kind) in [
        ("createTextNode", 1, "#text", 3),
        ("createComment", 1, "#comment", 8),
        ("createDocumentFragment", 0, "#document-fragment", 11),
        ("createProcessingInstruction", 2, "", 7),
    ] {
        builder.function(
            NativeFunction::from_copy_closure(move |_, args, cx| {
                let mut node_name = JsString::from(name);
                if kind == 7 {
                    node_name = required(args, 0)?.to_string(cx)?;
                }
                let text = if length > 0 {
                    required(args, length - 1)?.to_string(cx)?
                } else {
                    js_string!("")
                };
                let node = Target::from_data(Target::default(), cx)?;
                node.downcast_mut::<Target>().unwrap().node = true;
                node.create_data_property_or_throw(js_string!("nodeName"), node_name.clone(), cx)?;
                node.create_data_property_or_throw(js_string!("nodeType"), kind, cx)?;
                node.create_data_property_or_throw(js_string!("parentNode"), JsValue::null(), cx)?;
                node.create_data_property_or_throw(js_string!("textContent"), text.clone(), cx)?;
                if length > 0 {
                    node.create_data_property_or_throw(js_string!("data"), text, cx)?;
                }
                if kind == 7 {
                    node.create_data_property_or_throw(js_string!("target"), node_name, cx)?;
                }
                Ok(node.into())
            }),
            JsString::from(method),
            length,
        );
    }
    builder
}

fn element(cx: &mut Context) -> JsObject {
    let proto = cx.get_data::<State>().unwrap().element_proto.clone();
    ObjectInitializer::with_native_data_and_proto(
        Target {
            node: true,
            parent: None,
            listeners: Vec::new(),
            serial: 0,
            clicking: false,
        },
        proto,
        cx,
    )
    .build()
}

pub fn elements(data: &serde_json::Value, cx: &mut Context) -> JsResult<Vec<JsObject>> {
    let mut nodes = Vec::new();
    for value in data["nodes"].as_array().into_iter().flatten() {
        let obj = element(cx);
        for (key, field) in value.as_object().into_iter().flatten() {
            let value = JsValue::from_json(field, cx)?;
            obj.create_data_property_or_throw(JsString::from(key.as_str()), value, cx)?;
        }
        let tag = obj.get(js_string!("tagName"), cx)?;
        obj.create_data_property_or_throw(js_string!("nodeName"), tag, cx)?;
        nodes.push(obj);
    }
    Ok(nodes)
}

pub fn connect(
    data: &serde_json::Value,
    nodes: &[JsObject],
    doc: &JsObject,
    cx: &mut Context,
) -> JsResult<()> {
    for (i, node) in nodes.iter().enumerate() {
        let parent = data["parents"][i]
            .as_u64()
            .and_then(|v| nodes.get(v as usize))
            .unwrap_or(doc);
        node.downcast_mut::<Target>().unwrap().parent = Some(parent.clone());
        let tag = data["nodes"][i]["tagName"].as_str();
        let key = match tag {
            Some("HTML") => Some("documentElement"),
            Some("BODY") => Some("body"),
            _ => None,
        };
        if let Some(key) = key {
            doc.create_data_property_or_throw(JsString::from(key), node.clone(), cx)?;
        }
        if let Some(source) = data["onclick"][i].as_str() {
            let constructor = cx.intrinsics().constructors().function().constructor();
            match constructor.construct(
                &[js_string!("event").into(), JsString::from(source).into()],
                None,
                cx,
            ) {
                Ok(callback) => set_handler(node, js_string!("click"), Some(callback), cx)?,
                Err(e) => eprintln!("inline onclick: {e}"),
            }
        }
    }
    Ok(())
}
