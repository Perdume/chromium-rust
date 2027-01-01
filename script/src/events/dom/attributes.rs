// Blink DOMTokenList, Attr and Element attribute mutation paths.
use super::*;
use boa_engine::object::builtins::JsArray;

#[derive(Trace, Finalize, JsData)]
struct Tokens {
    element: JsObject,
}
fn element_of(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .and_then(|o| o.downcast_ref::<Tokens>().map(|t| t.element.clone()))
        .ok_or_else(|| invalid("Expected DOMTokenList"))
}
fn split(o: &JsObject) -> Vec<String> {
    let mut items = Vec::new();
    if let Some(value) = attr(o, "class") {
        for word in value.to_std_string_lossy().split_ascii_whitespace() {
            if !items.iter().any(|s| s == word) {
                items.push(word.to_string())
            }
        }
    }
    items
}
fn tokens(name: &str, v: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = element_of(v)?;
    if name == "item" {
        let index = required(args, 0)?.to_u32(cx)? as usize;
        return Ok(split(&o)
            .get(index)
            .map(|s| JsString::from(s.as_str()).into())
            .unwrap_or_else(JsValue::null));
    }
    if name == "toString" {
        return Ok(attr(&o, "class").unwrap_or_default().into());
    }
    let args_str = match name {
        "toggle" | "contains" => {
            required(args, 0)?;
            &args[..1]
        }
        "replace" => {
            required(args, 1)?;
            &args[..2]
        }
        _ => args,
    };
    let words = args_str
        .iter()
        .map(|v| v.to_string(cx).map(|s| s.to_std_string_lossy()))
        .collect::<JsResult<Vec<_>>>()?;
    let mut list = split(&o);
    if name == "contains" {
        return Ok(list.contains(&words[0]).into());
    }
    for word in &words {
        if word.is_empty() {
            return Err(event::exception("SyntaxError", cx)?);
        }
        if word.contains([' ', '\n', '\r', '\t', '\x0c']) {
            return Err(event::exception("InvalidCharacterError", cx)?);
        }
    }
    let mut result = JsValue::undefined();
    match name {
        "add" => {
            for word in words {
                if !list.contains(&word) {
                    list.push(word)
                }
            }
        }
        "remove" => {
            if attr(&o, "class").is_none() {
                return Ok(result);
            }
            list.retain(|v| !words.contains(v))
        }
        "toggle" => {
            let has = list.contains(&words[0]);
            let want = args
                .get(1)
                .filter(|v| !v.is_undefined())
                .map_or(!has, JsValue::to_boolean);
            if has == want {
                return Ok(want.into());
            }
            if want {
                list.push(words[0].clone())
            } else {
                list.retain(|s| s != &words[0])
            }
            result = want.into();
        }
        "replace" => {
            let Some(idx) = list.iter().position(|s| s == &words[0]) else {
                return Ok(false.into());
            };
            if list[..idx].contains(&words[1]) {
                list.remove(idx);
            } else {
                list[idx] = words[1].clone();
                let mut i = 0;
                list.retain(|s| {
                    i += 1;
                    i <= idx + 1 || s != &words[1]
                });
            }
            result = true.into()
        }
        _ => unreachable!(),
    }
    change_attr(&o, "class".into(), Some(JsString::from(list.join(" "))), cx)?;
    Ok(result)
}
impl Class for Tokens {
    const NAME: &'static str = "DOMTokenList";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (name, len) in [
            ("add", 0),
            ("remove", 0),
            ("replace", 2),
            ("toggle", 1),
            ("contains", 1),
            ("item", 1),
            ("toString", 0),
        ] {
            class.method(
                JsString::from(name),
                len,
                NativeFunction::from_copy_closure(move |v, args, cx| tokens(name, v, args, cx)),
            );
        }
        let len = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, _, _| Ok(split(&element_of(v)?).len().into())),
        )
        .build();
        let value = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, _, _| {
                Ok(attr(&element_of(v)?, "class").unwrap_or_default().into())
            }),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, args, cx| {
                change_attr(
                    &element_of(v)?,
                    "class".into(),
                    Some(required(args, 0)?.to_string(cx)?),
                    cx,
                )?;
                Ok(JsValue::undefined())
            }),
        )
        .build();
        class
            .accessor(js_string!("length"), Some(len), None, ACCESS)
            .accessor(js_string!("value"), Some(value), Some(set), ACCESS);
        Ok(())
    }
}
pub(super) fn classes(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if let Some(list) = get(o, |n| n.classes.clone()) {
        return Ok(list.into());
    }
    let list = Tokens::from_data(Tokens { element: o.clone() }, cx)?;
    update(o, |n| n.classes = Some(list.clone()));
    Ok(list.into())
}

#[derive(Trace, Finalize, JsData)]
struct Attr {
    key: String,
    owner: Option<JsObject>,
    detached: JsString,
}
fn attribute(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Attr>())
        .ok_or_else(|| invalid("Expected Attr"))
}
impl Class for Attr {
    const NAME: &'static str = "Attr";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            boa_engine::JsSymbol::to_string_tag(),
            js_string!("Attr"),
            Attribute::CONFIGURABLE,
        );
        for name in [
            "name",
            "localName",
            "nodeName",
            "value",
            "nodeValue",
            "textContent",
            "ownerElement",
            "nodeType",
        ] {
            let getter = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |v, _, _| {
                    let a = attribute(v)?;
                    let data = a.downcast_ref::<Attr>().unwrap();
                    Ok(match name {
                        "ownerElement" => nullable(data.owner.clone()),
                        "nodeType" => 2.into(),
                        "name" | "localName" | "nodeName" => {
                            JsString::from(data.key.as_str()).into()
                        }
                        _ => data
                            .owner
                            .as_ref()
                            .and_then(|o| attr(o, &data.key))
                            .unwrap_or_else(|| data.detached.clone())
                            .into(),
                    })
                }),
            )
            .build();
            let setter = matches!(name, "value" | "nodeValue" | "textContent").then(|| {
                FunctionObjectBuilder::new(
                    class.context().realm(),
                    NativeFunction::from_fn_ptr(|v, args, cx| {
                        let a = attribute(v)?;
                        let text = required(args, 0)?.to_string(cx)?;
                        let mut data = a.downcast_mut::<Attr>().unwrap();
                        if let Some(o) = &data.owner {
                            change_attr(o, data.key.clone(), Some(text), cx)?
                        } else {
                            data.detached = text
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .build()
            });
            class.accessor(JsString::from(name), Some(getter), setter, ACCESS);
        }
        Ok(())
    }
}
pub(super) fn detach(o: &JsObject, key: &str) {
    if let Some(a) = update(o, |n| n.attr_nodes.remove(key)) {
        let mut data = a.downcast_mut::<Attr>().unwrap();
        data.detached = attr(o, key).unwrap_or_default();
        data.owner = None;
    }
}
pub(super) fn map(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    let mut items = vec![];
    for key in get(o, |n| {
        n.attrs.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>()
    }) {
        let a = if let Some(a) = get(o, |n| n.attr_nodes.get(&key).cloned()) {
            a
        } else {
            let a = Attr::from_data(
                Attr {
                    owner: Some(o.clone()),
                    key: key.clone(),
                    detached: JsString::default(),
                },
                cx,
            )?;
            update(o, |n| n.attr_nodes.insert(key, a.clone()));
            a
        };
        items.push(JsValue::from(a));
    }
    Ok(JsArray::from_iter(items, cx).into())
}
pub(super) fn namespaced(
    name: &str,
    o: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let ns = required(args, 0)?;
    let ns = if ns.is_null_or_undefined() {
        String::new()
    } else {
        ns.to_string(cx)?.to_std_string_lossy()
    };
    let qualified = required(args, 1)?.to_string(cx)?.to_std_string_lossy();
    let key = if name == "setAttributeNS" {
        qualified.rsplit(':').next().unwrap().to_string()
    } else {
        qualified.clone()
    };
    let value = if name == "setAttributeNS" {
        Some(required(args, 2)?.to_string(cx)?)
    } else {
        None
    };
    if key != qualified && ns.is_empty() {
        return Err(event::exception("NamespaceError", cx)?);
    }
    let pair = (ns.clone(), key.clone());
    let old = if ns.is_empty() {
        attr(o, &key)
    } else {
        get(o, |n| n.namespaced.get(&pair).cloned())
    };
    match name {
        "getAttributeNS" => return Ok(old.map(Into::into).unwrap_or_else(JsValue::null)),
        "hasAttributeNS" => return Ok(old.is_some().into()),
        _ => (),
    }
    if ns.is_empty() {
        change_attr(o, key, value, cx)?;
    } else if value.is_some() || old.is_some() {
        Change {
            attribute: Some(&key),
            namespace: Some(&ns),
            old,
            ..Change::default()
        }
        .enqueue(o, cx)?;
        update(o, |n| {
            if let Some(value) = value {
                n.namespaced.insert(pair, value);
            } else {
                n.namespaced.remove(&pair);
            }
        })
    }
    Ok(JsValue::undefined())
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Attr>()?;
    cx.register_global_class::<Tokens>()
}
