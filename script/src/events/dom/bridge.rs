// Element slots remain stable across JS turns. Text and comments have
// identity in the JS tree but cross IPC inline, in document order.
use super::*;
use serde_json::{Value, json};
use std::collections::HashMap;
pub fn elements(data: &Value, cx: &mut Context) -> JsResult<Vec<JsObject>> {
    let mut nodes = Vec::new();
    for value in data["nodes"].as_array().into_iter().flatten() {
        let obj = element(value["tagName"].as_str().unwrap_or("div"), None, cx);
        for (k, v) in value["attrs"].as_object().into_iter().flatten() {
            if let Some(s) = v.as_str() {
                set_attr(&obj, k.clone(), Some(JsString::from(s)))
            }
        }
        for (k, field) in value.as_object().into_iter().flatten() {
            match k.as_str() {
                "id" | "className" => {
                    if let Some(s) = field.as_str() {
                        set_attr(
                            &obj,
                            if k == "id" { "id" } else { "class" }.into(),
                            Some(JsString::from(s)),
                        )
                    }
                }
                "template" | "tagName" | "children" | "textContent" | "innerText" | "attrs" => (),
                _ => {
                    obj.create_data_property_or_throw(
                        JsString::from(k.as_str()),
                        JsValue::from_json(field, cx)?,
                        cx,
                    )?;
                }
            }
        }
        nodes.push(obj);
    }
    Ok(nodes)
}
pub fn connect(data: &Value, nodes: &[JsObject], doc: &JsObject, cx: &mut Context) -> JsResult<()> {
    if let Some(name) = data["doctype"].as_str() {
        edit::link(
            doc,
            &make(10, name, JsString::default(), Some(doc.clone()), cx),
        );
    }
    for (i, o) in nodes.iter().enumerate() {
        update(o, |n| n.owner = Some(doc.clone()));
        if data["parents"][i].is_null() {
            edit::link(doc, o);
        }
        let value = &data["nodes"][i];
        if let Some(markup) = value["template"].as_str() {
            parser::replace(o, false, &JsString::from(markup), cx)?;
        }
        if let Some(list) = value["children"].as_array() {
            for desc in list {
                let child = if let Some(idx) = desc.as_u64() {
                    nodes
                        .get(idx as usize)
                        .cloned()
                        .ok_or_else(|| invalid("Bad element slot"))?
                } else if let Some(s) = desc.as_str() {
                    chars(3, JsString::from(s), Some(doc.clone()), cx)
                } else {
                    chars(
                        8,
                        JsString::from(desc["comment"].as_str().unwrap_or_default()),
                        Some(doc.clone()),
                        cx,
                    )
                };
                edit::link(o, &child);
            }
        } else if let Some(s) = value["textContent"].as_str() {
            edit::link(o, &chars(3, JsString::from(s), Some(doc.clone()), cx));
        }
        if let Some(source) = data["onclick"][i].as_str() {
            let constructor = cx.intrinsics().constructors().function().constructor();
            match constructor.construct(
                &[js_string!("event").into(), JsString::from(source).into()],
                None,
                cx,
            ) {
                Ok(callback) => set_handler(o, js_string!("click"), Some(callback), cx)?,
                Err(e) => eprintln!("inline onclick: {e}"),
            }
        }
    }
    Ok(())
}

#[allow(clippy::mutable_key_type)]
pub fn snapshot(
    doc: &JsObject,
    nodes: &mut Vec<JsObject>,
    cx: &mut Context,
) -> JsResult<Vec<Value>> {
    // Read JS properties before traversal. A style getter can run arbitrary
    // script, including a mutation of an already visited sibling.
    let mut styles = Vec::new();
    let mut slots: HashMap<_, _> = nodes
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, o)| (o, i))
        .collect();
    loop {
        let mut cursor = 0;
        while cursor <= nodes.len() {
            let list = if cursor == 0 {
                children(doc)
            } else {
                children(&nodes[cursor - 1])
            };
            cursor += 1;
            for child in list {
                if kind(&child) == 1 && !slots.contains_key(&child) {
                    if nodes.len() >= 16384 {
                        return Err(invalid("Element slot budget exceeded"));
                    }
                    slots.insert(child.clone(), nodes.len());
                    nodes.push(child);
                }
            }
        }
        if styles.len() == nodes.len() {
            break;
        }
        for item in &nodes[styles.len()..] {
            styles.push(
                item.get(js_string!("style"), cx)?
                    .to_json(cx)?
                    .unwrap_or(Value::Null),
            );
        }
    }
    let mut rows = Vec::with_capacity(nodes.len());
    for (o, style) in nodes.iter().zip(styles) {
        let mut attrs = serde_json::Map::new();
        let tag = get(o, |n| {
            for (key, value) in &n.attrs {
                attrs.insert(key.clone(), Value::String(value.to_std_string_lossy()));
            }
            n.name.to_std_string_lossy()
        });
        let mut list = Vec::new();
        for child in children(o) {
            list.push(get(&child, |v| match v.kind {
                1 => json!(slots[&child]),
                3 | 4 => Value::String(v.text.to_std_string_lossy()),
                _ => json!({"comment":v.text.to_std_string_lossy()}),
            }));
        }
        rows.push(json!({"tagName":tag,"attrs":attrs,"children":list,"style":style}));
    }
    Ok(rows)
}
