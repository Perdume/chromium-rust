// Element slots remain stable across JS turns. Text and comments have
// identity in the JS tree but cross IPC inline, in document order.
use super::*;
use serde_json::{Value, json};
use std::collections::HashMap;
pub fn elements(data: &Value, cx: &mut Context) -> JsResult<Vec<JsObject>> {
    let mut nodes = Vec::new();
    for value in data["nodes"].as_array().into_iter().flatten() {
        let tag = value["tagName"].as_str().unwrap_or("div");
        let obj = if let Some(ns) = value["namespaceURI"].as_str() {
            element_ns(ns, tag, None, cx)
        } else {
            element(tag, None, cx)
        };
        if let Some(entries) = value["orderedAttrs"].as_array() {
            for entry in entries {
                if let (Some(ns), Some(q), Some(s)) =
                    (entry[0].as_str(), entry[1].as_str(), entry[2].as_str())
                {
                    attributes::parsed(&obj, ns.into(), q.into(), JsString::from(s));
                }
            }
        }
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
                "namespaceURI" | "template" | "tagName" | "children" | "textContent"
                | "innerText" | "attrs" | "orderedAttrs" | "style" => (),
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
fn decode(
    desc: &Value,
    nodes: &[JsObject],
    doc: &JsObject,
    cx: &mut Context,
) -> JsResult<JsObject> {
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
    Ok(child)
}

fn initialize(
    data: &Value,
    i: usize,
    o: &JsObject,
    doc: &JsObject,
    cx: &mut Context,
) -> JsResult<()> {
    update(o, |n| {
        n.owner = Some(doc.clone());
        n.started = n.name == "SCRIPT";
    });
    if let Some(markup) = data["nodes"][i]["template"].as_str() {
        parser::replace(o, false, &JsString::from(markup), cx)?;
    }
    let details = get(o, |n| n.name == "DETAILS");
    if details && attr(o, "open").is_some() {
        queue_toggle(o, false, cx);
    }
    for name in [
        "click", "load", "error", "toggle", "invalid", "submit", "reset", "formdata",
    ]
    .into_iter()
    .chain(crate::events::EFFECTS)
    {
        let source = if name == "click" {
            data["onclick"][i].as_str()
        } else if crate::events::EFFECTS.contains(&name)
            || (name == "toggle" && details)
            || (matches!(name, "load" | "error")
                && get(o, |n| n.name == "SCRIPT" || n.name == "IMG"))
            || (name == "invalid" && validity::listed(o))
            || (matches!(name, "submit" | "reset" | "formdata") && select::tag(o, "FORM"))
        {
            data["nodes"][i]["attrs"][format!("on{name}")].as_str()
        } else {
            None
        };
        let Some(source) = source else { continue };
        let raw = JsObject::from_proto_and_data(None, RawHandler(JsString::from(source)));
        set_handler(o, JsString::from(name), Some(raw), cx)?;
    }
    Ok(())
}

// The parser appended each element before parsing its children. Replay
// in that order, so a subtree observer sees the script's text separately.
pub fn resume(
    data: &Value,
    nodes: &mut Vec<JsObject>,
    doc: &JsObject,
    cx: &mut Context,
) -> JsResult<()> {
    let old = nodes.len();
    let extra = elements(data, cx)?;
    for (i, o) in extra.iter().enumerate() {
        initialize(data, i, o, doc, cx)?;
    }
    select::parsed(&extra);
    nodes.extend(extra);
    let mut nested = HashMap::new();
    let mut roots = Vec::new();
    for change in data["changes"].as_array().into_iter().flatten() {
        let slot = change[0]
            .as_u64()
            .ok_or_else(|| invalid("Bad parser slot"))? as usize;
        if slot < old {
            roots.push((slot, change))
        } else {
            nested.insert(slot, change);
        }
    }
    enum Step<'a> {
        Run(usize, &'a Value),
        Insert(usize, usize, &'a Value),
    }
    let mut stack = roots
        .into_iter()
        .rev()
        .map(|(slot, c)| Step::Run(slot, c))
        .collect::<Vec<_>>();
    while let Some(step) = stack.pop() {
        match step {
            Step::Run(slot, change) => {
                let start = change[1].as_u64().unwrap() as usize;
                let count = change[2].as_u64().unwrap() as usize;
                let p = &nodes[slot];
                for _ in 0..count {
                    let removed = get(p, |n| n.children.get(start).cloned())
                        .ok_or_else(|| invalid("Bad parser offset"))?;
                    edit::splice(p, vec![], None, Some(removed), false, cx)?;
                }
                for (i, desc) in change[3].as_array().unwrap().iter().enumerate().rev() {
                    stack.push(Step::Insert(slot, start + i, desc));
                }
            }
            Step::Insert(slot, at, desc) => {
                let item = decode(desc, nodes, doc, cx)?;
                let p = &nodes[slot];
                let before = get(p, |n| n.children.get(at).cloned());
                if before.is_none() && parent(&item).is_none() {
                    Change {
                        added: std::slice::from_ref(&item),
                        previous: get(p, |n| n.children.last().cloned()),
                        ..Change::default()
                    }
                    .enqueue(p, cx)?;
                    range::child_edit(p, at, &[], 1, cx);
                    edit::link(p, &item);
                    custom::inserted(&item, cx);
                    select::changed(p, std::slice::from_ref(&item), &[]);
                } else {
                    edit::splice(p, vec![item], before, None, false, cx)?;
                }
                if let Some(child) = desc.as_u64().map(|n| n as usize)
                    && let Some(c) = nested.remove(&child)
                {
                    stack.push(Step::Run(child, c));
                }
            }
        }
    }
    shadow::declarative(&nodes[old..], cx)?;
    for o in &nodes[old..] {
        scripts::parsed(o);
    }
    if let Some(title) = data["title"].as_str() {
        doc.set(js_string!("title"), JsString::from(title), false, cx)?;
    }
    Ok(())
}

pub fn connect(data: &Value, nodes: &[JsObject], doc: &JsObject, cx: &mut Context) -> JsResult<()> {
    update(doc, |n| n.quirks = data["quirks"] == true);
    if let Some(name) = data["doctype"].as_str() {
        edit::link(
            doc,
            &make(10, name, JsString::default(), Some(doc.clone()), cx),
        );
    }
    for (i, o) in nodes.iter().enumerate() {
        if data["parents"][i].is_null() {
            edit::link(doc, o);
        }
        let value = &data["nodes"][i];
        if let Some(list) = value["children"].as_array() {
            for desc in list {
                let child = decode(desc, nodes, doc, cx)?;
                edit::link(o, &child);
            }
        } else if let Some(s) = value["textContent"].as_str() {
            edit::link(o, &chars(3, JsString::from(s), Some(doc.clone()), cx));
        }
        initialize(data, i, o, doc, cx)?;
    }
    shadow::declarative(nodes, cx)?;
    for o in nodes {
        scripts::parsed(o);
    }
    select::parsed(nodes);
    lists::window_names(doc, cx)
}

// CSSOM mutations are reflected into style attributes synchronously.
// Serializing the native attributes avoids executing page-defined getters.
#[allow(clippy::mutable_key_type)]
pub fn snapshot(
    doc: &JsObject,
    nodes: &mut Vec<JsObject>,
    cx: &mut Context,
    layout_only: bool,
) -> JsResult<Vec<Value>> {
    let mut slots: HashMap<_, _> = nodes
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, o)| (o, i))
        .collect();
    let mut cursor = 0;
    while cursor <= nodes.len() {
        let list = if cursor == 0 {
            children(doc)
        } else {
            let element = &nodes[cursor - 1];
            let mut list = children(element);
            if let Some(r) = get(element, |n| n.attached.clone()) {
                list.extend(children(&r));
            }
            list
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
    let mut rows = Vec::with_capacity(nodes.len());
    let now = crate::events::animations::playback::now(cx);
    let mut effects = String::new();
    let mut canvas_bytes = 8 * 1024 * 1024;
    for o in nodes.iter() {
        let mut attrs = serde_json::Map::new();
        let tag = get(o, |n| {
            for entry in &n.attrs {
                if entry.name.ns.is_empty() {
                    attrs.insert(
                        entry.name.qualified.clone(),
                        Value::String(entry.value.to_std_string_lossy()),
                    );
                }
            }
            n.name.to_std_string_lossy()
        });
        // Keep the light tree intact. The renderer validates the ownership
        // forest before using assignment positions to build the flat tree.
        let encode = |child: &JsObject| {
            get(child, |v| match v.kind {
                1 => json!(slots[child]),
                3 | 4 => Value::String(v.text.to_std_string_lossy()),
                _ => json!({"comment":v.text.to_std_string_lossy()}),
            })
        };
        let light = children(o);
        let list = light.iter().map(encode).collect::<Vec<_>>();
        let mut row = json!({"tagName":tag,"attrs":attrs,"children":list});
        if tag == "STYLE"
            && let Some(css) = sheets::rules::override_text(o)
        {
            row["children"] = json!([css]);
        }
        if tag == "STYLE"
            && let Some(media) = sheets::rules::media_text(o)
        {
            row["attrs"]["media"] = Value::String(media);
        }
        if rows.is_empty()
            && let Some(sheets) = sheets::adoption::snapshot(doc)
        {
            row["adopted"] = sheets;
        }
        if let Some(r) = get(o, |n| n.attached.clone()) {
            if let Some(sheets) = sheets::adoption::snapshot(&r) {
                row["adoptedShadow"] = sheets;
            }
            let positions = light
                .into_iter()
                .enumerate()
                .map(|(i, v)| (v, i))
                .collect::<HashMap<_, _>>();
            let mut distribution = Vec::new();
            for slot in descendants(&r).filter(|v| select::tag(v, "SLOT")) {
                let assigned = slots::assigned(&slot);
                if !assigned.is_empty() {
                    let indices = assigned.iter().map(|v| positions[v]).collect::<Vec<_>>();
                    distribution.push(json!([slots[&slot], indices]));
                }
            }
            row["shadow"] = Value::Array(children(&r).iter().map(encode).collect());
            row["distribution"] = Value::Array(distribution);
        }
        if matches!(
            tag.as_str(),
            "SELECT" | "INPUT" | "TEXTAREA" | "BUTTON" | "OUTPUT" | "FIELDSET" | "FORM" | "OBJECT"
        ) && get(o, Node::html)
        {
            let state = validity::style_state(o);
            row["formState"] = state;
        }
        if get(o, |n| n.html() && n.name == "OPTION") {
            row["optionSelected"] = Value::Bool(get(o, |n| n.selected));
        }
        if !get(o, Node::html) {
            row["namespaceURI"] = json!(get(o, |n| n
                .namespace
                .clone()
                .unwrap_or_default()
                .to_std_string_lossy()));
        }
        if !layout_only
            && (tag == "CANVAS" || tag == "IMG")
            && get(o, Node::html)
            && shadow::including_root(o) == *doc
        {
            let frame = if tag == "CANVAS" {
                canvas::frame(o, &mut canvas_bytes)?
            } else {
                pictures::frame(o, &mut canvas_bytes)?
            };
            if let Some(frame) = frame {
                row["pixels"] = frame;
            }
        }
        crate::events::animations::create::project(o, &mut row, &mut effects, now);
        rows.push(row);
    }
    if !effects.is_empty()
        && let Some(root) = rows.first_mut()
    {
        if root["adopted"].is_null() {
            root["adopted"] = json!([]);
        }
        root["adopted"]
            .as_array_mut()
            .unwrap()
            .push(json!([effects, ""]));
    }
    Ok(rows)
}

pub(crate) fn listens_in_shadow(o: &JsObject, cx: &Context) -> bool {
    get(o, |n| n.attached.clone()).is_some_and(|r| super::super::listens(&r, cx))
}
