// Blink HTMLSlotElement and SlotAssignment. Derive named distribution
// from the current tree so moves and duplicate names follow tree order.
use super::*;
use boa_engine::object::builtins::JsArray;

fn slot(o: &JsObject) -> bool {
    select::tag(o, "SLOT")
}
fn slottable(o: &JsObject) -> bool {
    matches!(kind(o), 1 | 3)
}
fn name(o: &JsObject) -> JsString {
    attr(o, "name").unwrap_or_default()
}
fn first(r: &JsObject, key: &JsString) -> Option<JsObject> {
    descendants(r).find(|v| slot(v) && name(v) == *key)
}
fn manual(o: &JsObject) -> Option<JsObject> {
    get(o, |n| n.manual_slot.clone())
}
fn attached(o: &JsObject) -> Option<JsObject> {
    get(o, |n| n.attached.clone())
}
pub(in crate::events) fn assigned_slot(o: &JsObject, public: bool) -> Option<JsObject> {
    if !slottable(o) {
        return None;
    }
    let r = attached(&parent(o)?)?;
    let data = shadow::info(&r)?;
    if public && data.closed {
        return None;
    }
    if data.manual {
        return manual(o).filter(|v| root(v) == r);
    }
    first(&r, &attr(o, "slot").unwrap_or_default())
}
pub(super) fn assigned(o: &JsObject) -> Vec<JsObject> {
    let r = root(o);
    let Some(data) = shadow::info(&r) else {
        return vec![];
    };
    if data.manual {
        return get(o, |n| n.manual_nodes.clone())
            .into_iter()
            .filter(|c| parent(c).as_ref() == Some(&data.host))
            .collect();
    }
    let key = name(o);
    if first(&r, &key).as_ref() != Some(o) {
        return vec![];
    }
    children(&data.host)
        .into_iter()
        .filter(|v| slottable(v) && attr(v, "slot").unwrap_or_default() == key)
        .collect()
}
fn distributed(o: &JsObject) -> Vec<JsObject> {
    let mut out = vec![];
    if shadow::host(&root(o)).is_none() {
        return out;
    }
    let mut stack = vec![o.clone()];
    while let Some(n) = stack.pop() {
        if slot(&n) && shadow::host(&root(&n)).is_some() {
            let mut list = assigned(&n);
            if list.is_empty() {
                list = children(&n).into_iter().filter(slottable).collect()
            }
            stack.extend(list.into_iter().rev())
        } else {
            out.push(n)
        }
    }
    out
}
pub(super) fn method(
    o: &JsObject,
    method: &str,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    if !slot(o) {
        return Err(invalid("Expected HTMLSlotElement"));
    }
    if method == "assign" {
        let mut nodes = vec![];
        let mut changed = Vec::new();
        for v in args {
            let child = node(v)?;
            if !slottable(&child) {
                return Err(invalid("Expected Element or Text"));
            }
            if !nodes.contains(&child) {
                nodes.push(child)
            }
        }
        let old = update(o, |n| std::mem::take(&mut n.manual_nodes));
        if nodes == old {
            update(o, |n| n.manual_nodes = nodes);
            return Ok(JsValue::undefined());
        }
        let scope = root(o);
        if shadow::host(&scope).is_some() {
            changed.push(o.clone())
        }
        for child in old {
            update(&child, |n| n.manual_slot = None)
        }
        for child in &nodes {
            if let Some(other) = manual(child) {
                if shadow::host(&root(&other)).is_some() && !changed.contains(&other) {
                    changed.push(other.clone())
                }
                update(&other, |n| n.manual_nodes.retain(|v| v != child));
            }
            update(child, |n| n.manual_slot = Some(o.clone()));
        }
        update(o, |n| n.manual_nodes = nodes);
        // Signal the slots in this shadow tree in tree order first.
        for current in descendants(&scope).filter(slot) {
            if let Some(i) = changed.iter().position(|s| s == &current) {
                mutations::signal_slot(changed.remove(i), cx);
            }
        }
        for other in changed {
            mutations::signal_slot(other, cx);
        }
        return Ok(JsValue::undefined());
    }
    let opts = args.get_or_undefined(0);
    let flatten = !opts.is_null_or_undefined()
        && opts
            .as_object()
            .ok_or_else(|| invalid("Expected AssignedNodesOptions"))?
            .get(js_string!("flatten"), cx)?
            .to_boolean();
    let nodes = if flatten { distributed(o) } else { assigned(o) };
    Ok(JsArray::from_iter(
        nodes
            .into_iter()
            .filter(|v| method == "assignedNodes" || kind(v) == 1)
            .map(JsValue::from),
        cx,
    )
    .into())
}

// Preserve the old distribution through an atomic splice. Slot notifications
// share the mutation observer microtask and are deduplicated in queue order.
#[derive(Default)]
pub(super) struct Snapshot(Vec<(JsObject, Vec<JsObject>, Vec<JsObject>)>);
impl Snapshot {
    fn record(&mut self, s: &JsObject) {
        if self.0.iter().any(|(o, _, _)| o == s) {
            return;
        }
        self.0.push((s.clone(), assigned(s), fallback(s)));
    }
    pub(super) fn watch(&mut self, p: &JsObject) {
        let r = root(p);
        if shadow::host(&r).is_some() {
            for s in descendants(&r).filter(slot) {
                self.record(&s)
            }
        }
        if let Some(r) = attached(p) {
            for s in descendants(&r).filter(slot) {
                self.record(&s)
            }
        }
    }
    pub(super) fn incoming(&mut self, p: &JsObject, nodes: &[JsObject]) {
        if shadow::host(&root(p)).is_none() {
            return;
        }
        for child in nodes {
            for s in std::iter::once(child.clone())
                .chain(descendants(child))
                .filter(slot)
            {
                self.record(&s)
            }
        }
    }
    pub(super) fn signal(self, cx: &mut Context) {
        for (s, old, children) in self.0 {
            let new = assigned(&s);
            if new != old
                || (new.is_empty() && shadow::host(&root(&s)).is_some() && fallback(&s) != children)
            {
                mutations::signal_slot(s, cx);
            }
        }
    }
}
fn fallback(s: &JsObject) -> Vec<JsObject> {
    children(s).into_iter().filter(slottable).collect()
}
