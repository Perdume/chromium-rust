// V8HTMLConstructor, CustomElementConstructionStack and the synchronous
// create-element / upgrade algorithms in CustomElementDefinition.
use super::*;

pub(super) fn interface(tag: &JsString) -> Option<&'static str> {
    Some(match tag.to_std_string_lossy().as_str() {
        "p" => "HTMLParagraphElement",
        "div" => "HTMLDivElement",
        "span" => "HTMLSpanElement",
        "button" => "HTMLButtonElement",
        "input" => "HTMLInputElement",
        "select" => "HTMLSelectElement",
        "option" => "HTMLOptionElement",
        "optgroup" => "HTMLOptGroupElement",
        "form" => "HTMLFormElement",
        "textarea" => "HTMLTextAreaElement",
        "fieldset" => "HTMLFieldSetElement",
        "output" => "HTMLOutputElement",
        "object" => "HTMLObjectElement",
        "a" => "HTMLAnchorElement",
        "area" => "HTMLAreaElement",
        "img" => "HTMLImageElement",
        "canvas" => "HTMLCanvasElement",
        "body" => "HTMLBodyElement",
        "script" => "HTMLScriptElement",
        "style" => "HTMLStyleElement",
        "slot" => "HTMLSlotElement",
        "details" => "HTMLDetailsElement",
        "abbr" | "address" | "article" | "aside" | "b" | "bdi" | "bdo" | "cite" | "code" | "dd"
        | "dfn" | "dt" | "em" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "i"
        | "kbd" | "main" | "mark" | "nav" | "noscript" | "rp" | "rt" | "ruby" | "s" | "samp"
        | "search" | "section" | "small" | "strong" | "sub" | "summary" | "sup" | "u" | "var"
        | "wbr" => "HTMLElement",
        _ => return None,
    })
}

pub(in crate::events::dom) fn construct(
    target: &JsValue,
    base: &str,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let ctor = constructor(target)?;
    let window = cx.get_data::<WindowRegistry>().unwrap();
    if window.html == ctor {
        return Err(invalid("Illegal HTMLElement constructor"));
    }
    let def = by_constructor(&window.registry, &ctor)
        .ok_or_else(|| invalid("Unregistered custom element"))?;
    let expected = if def.name == def.local {
        "HTMLElement"
    } else {
        interface(&def.local).unwrap()
    };
    if expected != base {
        return Err(invalid("Wrong HTML element interface"));
    }
    let proto = ctor.get(js_string!("prototype"), cx)?.as_object();
    // Only an upgrade has a construction stack entry. The empty marker
    // prevents a second super() from claiming the same element.
    let supplied = def.stack.borrow_mut().last_mut().map(Option::take);
    let obj = match supplied {
        Some(Some(o)) => o,
        Some(None) => return Err(invalid("Already constructed")),
        None => {
            let doc = document_object(cx)?;
            let o = element(&def.local.to_std_string_lossy(), Some(doc), cx);
            update(&o, |n| {
                n.custom = Some(def.clone());
                if def.name != def.local {
                    n.is_value = Some(def.name.clone())
                }
            });
            o
        }
    };
    if let Some(proto) = proto
        && !obj.set_prototype(Some(proto))
    {
        return Err(invalid("Cannot set custom prototype"));
    }
    Ok(obj.into())
}

fn identifier(o: &JsObject) -> Option<(JsString, JsString)> {
    get(o, |n| {
        if n.kind != 1 || !n.html() || n.custom.is_some() || n.custom_failed {
            return None;
        }
        let local = n.local_name();
        let name = if valid(&local) {
            local.clone()
        } else {
            n.is_value.clone()?
        };
        Some((local, name))
    })
}
fn candidate(o: &JsObject, cx: &Context) -> Option<Gc<Definition>> {
    let (local, name) = identifier(o)?;
    lookup(&global(cx), &name).filter(|d| d.local == local)
}
pub(in crate::events::dom) fn create(
    o: JsObject,
    options: Option<&JsValue>,
    cx: &mut Context,
) -> JsResult<JsValue> {
    if let Some(options) = options.and_then(JsValue::as_object) {
        let is = options.get(js_string!("is"), cx)?;
        if !is.is_undefined() {
            let name = is.to_string(cx)?;
            update(&o, |n| n.is_value = Some(name));
        }
    }
    let Some(def) = candidate(&o, cx) else {
        return Ok(o.into());
    };
    if owner(&o) != Some(document_object(cx)?) {
        return Ok(o.into());
    }
    if def.local != def.name {
        upgrade(&o, &def, cx);
        return Ok(o.into());
    }
    let result = def.constructor.construct(&[], None, cx).and_then(|obj| {
        node(&JsValue::from(obj.clone()))?;
        if kind(&obj) != 1 || !get(&obj, Node::html) {
            return Err(invalid("Expected an HTMLElement"));
        }
        if parent(&obj).is_some()
            || owner(&obj) != owner(&o)
            || get(&obj, |n| {
                !n.attrs.is_empty() || !n.children.is_empty() || n.local_name() != def.local
            })
        {
            return Err(exception::create("NotSupportedError", cx)?);
        }
        // A namespace prefix must not be visible to the constructor.
        let (name, qualified) = get(&o, |n| (n.name.clone(), n.qualified.clone()));
        update(&obj, |n| {
            n.name = name;
            n.qualified = qualified;
        });
        Ok(obj)
    });
    match result {
        Ok(v) => Ok(v.into()),
        Err(error) => {
            report(error, cx);
            update(&o, |n| n.custom_failed = true);
            o.set_prototype(Some(
                cx.get_data::<WindowRegistry>().unwrap().unknown.clone(),
            ));
            Ok(o.into())
        }
    }
}
pub(super) fn tree(root: &JsObject) -> Vec<JsObject> {
    let mut stack = vec![root.clone()];
    let mut elements = Vec::new();
    while let Some(o) = stack.pop() {
        get(&o, |n| {
            stack.extend(n.children.iter().rev().cloned());
            stack.extend(n.attached.iter().cloned());
            if n.kind == 1 {
                elements.push(o.clone())
            }
        })
    }
    elements
}
pub(super) fn upgrade_matching(root: &JsObject, def: &Gc<Definition>, cx: &mut Context) {
    for o in tree(root) {
        if identifier(&o).is_some_and(|(local, name)| local == def.local && name == def.name) {
            upgrade(&o, def, cx)
        }
    }
}
pub(in crate::events::dom) fn upgrade_tree(root: &JsObject, cx: &mut Context) {
    if !active(cx) {
        return;
    }
    for o in tree(root) {
        try_upgrade(&o, cx);
    }
}
pub(super) fn try_upgrade(o: &JsObject, cx: &mut Context) {
    if let Some(def) = candidate(o, cx) {
        upgrade(o, &def, cx)
    }
}
fn upgrade(o: &JsObject, def: &Gc<Definition>, cx: &mut Context) {
    let attrs = get(o, |n| n.attrs.clone());
    let connected = shadow::connected(o);
    update(o, |n| n.custom_failed = true);
    if get(o, |n| n.attached.is_some()) && def.disabled.iter().any(|s| s == "shadow") {
        if let Ok(error) = exception::create("NotSupportedError", cx) {
            report(error, cx)
        }
        return;
    }
    def.stack.borrow_mut().push(Some(o.clone()));
    let result = def.constructor.construct(&[], None, cx);
    let consumed = matches!(def.stack.borrow_mut().pop(), Some(None));
    match result {
        Err(error) => report(error, cx),
        Ok(result) if result != *o || !consumed => report(invalid("Invalid upgrade result"), cx),
        Ok(_) => {
            update(o, |n| {
                n.custom_failed = false;
                n.custom = Some(def.clone())
            });
            for entry in attrs {
                attribute(o, &entry.name, None, Some(entry.value.clone()), cx);
            }
            if connected {
                reactions::call(o, &def.connected, &[], cx);
            }
        }
    }
}
