// ContainerNode::EnsurePreInsertionValidity, InsertBefore, ReplaceChild,
// CollectChildrenAndRemoveFromOldParent and Node's ChildNode algorithms.
use super::*;
use std::collections::HashSet;

fn set_parent(child: &JsObject, p: Option<JsObject>) {
    if p.is_none()
        && let Some(doc) = owner(child)
        && let Some(focused) = get(&doc, |n| n.focused.clone())
        && shadow::includes(child, &focused)
    {
        update(&doc, |n| n.focused = None);
    }
    child.downcast_mut::<Target>().unwrap().parent = p;
}
pub(super) fn link(p: &JsObject, child: &JsObject) {
    set_parent(child, Some(p.clone()));
    update(p, |n| n.children.push(child.clone()));
}
fn hierarchy(cx: &mut Context) -> JsResult<()> {
    Err(event::exception("HierarchyRequestError", cx)?)
}
fn require_child(p: &JsObject, child: &JsObject, cx: &mut Context) -> JsResult<()> {
    if parent(child).as_ref() != Some(p) {
        return Err(event::exception("NotFoundError", cx)?);
    }
    Ok(())
}
pub(super) fn replace_all(p: &JsObject, nodes: Vec<JsObject>, cx: &mut Context) -> JsResult<()> {
    splice(p, nodes, None, None, true, cx)
}
// Node::moveBefore preserves focus and passes a single move reaction
// to elements that implement connectedMoveCallback.
pub(super) fn move_before(p: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let child = node(required(args, 0)?)?;
    let reference = required(args, 1)?;
    let anchor = if reference.is_null_or_undefined() {
        None
    } else {
        Some(node(reference)?)
    };
    if !matches!(kind(&child), 1 | 3 | 4 | 7 | 8)
        || shadow::including_root(p) != shadow::including_root(&child)
    {
        return Err(event::exception("HierarchyRequestError", cx)?);
    }
    splice_impl(p, vec![child], anchor, None, false, true, cx)?;
    Ok(JsValue::undefined())
}
pub(super) fn splice(
    p: &JsObject,
    inputs: Vec<JsObject>,
    anchor: Option<JsObject>,
    remove: Option<JsObject>,
    clear: bool,
    cx: &mut Context,
) -> JsResult<()> {
    splice_impl(p, inputs, anchor, remove, clear, false, cx)
}
// Build the final order before detaching any node. A reference which is
// itself being inserted is advanced to the first surviving sibling.
#[allow(clippy::mutable_key_type)] // JsObject equality and hashing use identity.
fn splice_impl(
    p: &JsObject,
    inputs: Vec<JsObject>,
    anchor: Option<JsObject>,
    remove: Option<JsObject>,
    clear: bool,
    atomic: bool,
    cx: &mut Context,
) -> JsResult<()> {
    if !matches!(kind(p), 1 | 9 | 11) || inputs.iter().any(|v| shadow::includes(v, p)) {
        return hierarchy(cx);
    }
    for r in anchor.iter().chain(&remove) {
        require_child(p, r, cx)?;
    }
    let mut moving = Vec::new();
    let mut fragments = HashSet::new();
    for child in inputs {
        if kind(&child) == 11 {
            if fragments.insert(child.clone()) {
                moving.extend(children(&child))
            }
        } else {
            moving.push(child)
        }
    }
    let mut seen = HashSet::new();
    moving.reverse();
    moving.retain(|v| seen.insert(v.clone()));
    moving.reverse();
    if moving
        .iter()
        .any(|v| matches!(kind(v), 2 | 9) || kind(v) == 10 && kind(p) != 9)
    {
        return hierarchy(cx);
    }
    let old = children(p);
    let mut next = Vec::new();
    let mut at = None;
    if !clear {
        for child in &old {
            if anchor.as_ref() == Some(child) {
                at = Some(next.len());
            }
            if !seen.contains(child) && remove.as_ref() != Some(child) {
                next.push(child.clone());
            }
        }
    }
    let pos = at.unwrap_or(next.len());
    next.splice(pos..pos, moving.iter().cloned());
    if kind(p) == 9 {
        let (mut doctype, mut html) = (false, false);
        for item in &next {
            match kind(item) {
                1 if !html => html = true,
                10 if !doctype && !html => doctype = true,
                7 | 8 => (),
                _ => return hierarchy(cx),
            }
        }
        // The top-level render root is owned by the HTML parser.
        if p.downcast_ref::<Target>().unwrap().parent.is_some()
            && old.iter().find(|o| kind(o) == 1) != next.iter().find(|o| kind(o) == 1)
        {
            return hierarchy(cx);
        }
    }
    if moving.iter().any(|c| {
        kind(c) == 1
            && parent(c).is_some_and(|old| {
                old != *p
                    && kind(&old) == 9
                    && old.downcast_ref::<Target>().unwrap().parent.is_some()
            })
    }) {
        return hierarchy(cx);
    }
    let removed = if clear {
        old.as_slice()
    } else {
        remove
            .as_ref()
            .filter(|c| !seen.contains(*c))
            .map(std::slice::from_ref)
            .unwrap_or_default()
    };
    let changes = custom::changes(p, &moving, removed, cx);
    let mut slots = slots::Snapshot::default();
    slots.watch(p);
    slots.incoming(p, &moving);
    for child in &moving {
        if let Some(old) = parent(child)
            && old != *p
        {
            slots.watch(&old)
        }
    }
    // Blink removes an incoming child before starting the replacement
    // scope. Fragment contents are removed in a single operation. For
    // replace-all, existing children belong to the combined record.
    for child in &moving {
        let Some(prev) = parent(child) else { continue };
        if prev == *p && clear {
            continue;
        }
        let list = children(&prev);
        if fragments.contains(&prev) {
            Change {
                removed: &list,
                ..Change::default()
            }
            .enqueue(&prev, cx)?;
            range::child_edit(&prev, 0, &list, 0, cx);
            update(&prev, |n| n.children.clear());
            for c in list {
                set_parent(&c, None)
            }
        } else {
            let idx = list.iter().position(|v| v == child).expect("linked child");
            Change {
                removed: std::slice::from_ref(child),
                previous: idx.checked_sub(1).map(|i| list[i].clone()),
                next: list.get(idx + 1).cloned(),
                ..Change::default()
            }
            .enqueue(&prev, cx)?;
            range::child_edit(&prev, idx, std::slice::from_ref(child), 0, cx);
            update(&prev, |n| n.children.remove(idx));
            if !atomic {
                set_parent(child, None);
            }
            select::changed(&prev, &[], std::slice::from_ref(child));
        }
    }
    if !moving.is_empty() || !removed.is_empty() {
        Change {
            added: &moving,
            removed,
            previous: pos.checked_sub(1).map(|i| next[i].clone()),
            next: next.get(pos + moving.len()).cloned(),
            ..Change::default()
        }
        .enqueue(p, cx)?;
        range::child_edit(p, pos, removed, moving.len(), cx);
    }
    for child in &old {
        if clear || remove.as_ref() == Some(child) {
            set_parent(child, None)
        }
    }
    let doc = owner(p);
    for child in &moving {
        set_parent(child, Some(p.clone()));
        if owner(child) != doc {
            shadow::adopt(child, doc.clone());
        }
    }
    update(p, |n| n.children = next);
    slots.signal(cx);
    select::changed(p, &moving, removed);
    validity::checkable::moved(&moving);
    changes.invoke(atomic, cx);
    if !atomic {
        scripts::inserted(p, &moving, cx);
    }
    Ok(())
}

pub(super) fn mutate(
    name: &str,
    o: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    match name {
        "appendChild" | "insertBefore" | "replaceChild" | "removeChild" => {
            let item = node(required(args, 0)?)?;
            let mut anchor = None;
            let mut remove = None;
            if name == "insertBefore" && !required(args, 1)?.is_null_or_undefined() {
                anchor = Some(node(&args[1])?)
            }
            if name == "replaceChild" {
                remove = Some(node(required(args, 1)?)?);
                anchor = remove.clone();
            }
            let mut nodes = vec![];
            if name == "removeChild" {
                remove = Some(item.clone())
            } else {
                nodes.push(item.clone())
            }
            splice(o, nodes, anchor, remove.clone(), false, cx)?;
            return Ok(remove.unwrap_or(item).into());
        }
        _ => (),
    }
    let mut nodes = Vec::new();
    if name != "remove" {
        for value in args {
            nodes.push(match node(value) {
                Ok(n) => n,
                Err(_) => chars(3, value.to_string(cx)?, owner(o), cx),
            });
        }
    }
    match name {
        "replaceChildren" => replace_all(o, nodes, cx)?,
        "append" | "prepend" => {
            let first = if name == "prepend" {
                get(o, |n| n.children.first().cloned())
            } else {
                None
            };
            splice(o, nodes, first, None, false, cx)?;
        }
        _ => {
            if let Some(p) = parent(o) {
                let anchor = if name == "after" {
                    sibling(o, true, false)
                } else {
                    Some(o.clone())
                };
                let remove = matches!(name, "remove" | "replaceWith").then(|| o.clone());
                splice(&p, nodes, anchor, remove, false, cx)?;
            }
        }
    }
    Ok(JsValue::undefined())
}

pub(super) fn merge_next(o: &JsObject, cx: &mut Context) -> JsResult<bool> {
    if kind(o) != 3 {
        return Ok(false);
    }
    let Some(next) = sibling(o, true, false).filter(|n| kind(n) == 3) else {
        return Ok(false);
    };
    let text = get(&next, |n| n.text.clone());
    if !text.is_empty() {
        assign_text(
            o,
            get(o, |n| JsString::concat(n.text.as_str(), text.as_str())),
            cx,
        )?;
    }
    range::merge(o, &next, text.len(), cx);
    mutate("remove", &next, &[], cx)?;
    Ok(true)
}
pub(super) fn normalize(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    for t in descendants(o).filter(|n| kind(n) == 3).collect::<Vec<_>>() {
        if parent(&t).is_none() {
            continue;
        }
        if get(&t, |n| n.text.is_empty()) {
            mutate("remove", &t, &[], cx)?;
        } else {
            while merge_next(&t, cx)? {}
        }
    }
    Ok(())
}
#[allow(clippy::mutable_key_type)] // Template contents can reference a template again.
pub(super) fn markup(o: &JsObject, outer: bool) -> String {
    let mut out = String::new();
    let mut templates = HashSet::new();
    let mut stack = if outer { vec![o.clone()] } else { children(o) }
        .into_iter()
        .rev()
        .map(|c| (c, false))
        .collect::<Vec<_>>();
    while let Some((child, close)) = stack.pop() {
        get(&child, |n| {
            let text = n.text.to_std_string_lossy();
            let tag = n.name.to_std_string_lossy().to_ascii_lowercase();
            if close {
                out.push_str(&format!("</{tag}>"));
                return;
            }
            match n.kind {
                1 => {
                    out.push('<');
                    out.push_str(&tag);
                    for entry in &n.attrs {
                        let (key, value) = (&entry.name.qualified, &entry.value);
                        let value = value
                            .to_std_string_lossy()
                            .replace('&', "&amp;")
                            .replace('"', "&quot;")
                            .replace('\u{a0}', "&nbsp;");
                        out.push_str(&format!(" {key}=\"{value}\""));
                    }
                    out.push('>');
                    if !matches!(
                        tag.as_str(),
                        "area"
                            | "base"
                            | "br"
                            | "col"
                            | "embed"
                            | "hr"
                            | "img"
                            | "input"
                            | "link"
                            | "meta"
                            | "param"
                            | "source"
                            | "track"
                            | "wbr"
                    ) {
                        stack.push((child.clone(), true));
                        if let Some(root) = &n.content {
                            if !templates.insert(root.clone()) {
                                return;
                            }
                            stack.extend(children(root).into_iter().rev().map(|c| (c, false)));
                        } else {
                            stack.extend(n.children.iter().rev().cloned().map(|c| (c, false)));
                        }
                    }
                }
                8 => out.push_str(&format!("<!--{text}-->")),
                7 => out.push_str(&format!("<?{tag} {text}>")),
                _ => out.push_str(
                    &text
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;")
                        .replace('\u{a0}', "&nbsp;"),
                ),
            }
        })
    }
    out
}
