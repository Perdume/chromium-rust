// Collect the affected elements before the splice, then invoke reactions
// against the committed tree. Callbacks may synchronously edit it again.
use super::*;
pub(super) fn call(o: &JsObject, callback: &Option<JsObject>, args: &[JsValue], cx: &mut Context) {
    if let Some(f) = callback
        && let Err(err) = f.call(&o.clone().into(), args, cx)
    {
        report(err, cx)
    }
}
pub(in crate::events::dom) fn attribute(
    o: &JsObject,
    name: &attributes::Name,
    old: Option<JsString>,
    value: Option<JsString>,
    cx: &mut Context,
) {
    let Some(def) = get(o, |n| n.custom.clone()) else {
        return;
    };
    let local = JsString::from(name.local());
    if !def.observed.contains(&local) {
        return;
    }
    let ns = if name.ns.is_empty() {
        JsValue::null()
    } else {
        JsString::from(name.ns.as_str()).into()
    };
    let to_value = |v: Option<JsString>| v.map_or_else(JsValue::null, Into::into);
    call(
        o,
        &def.changed,
        &[local.into(), to_value(old), to_value(value), ns],
        cx,
    );
}

#[derive(Default)]
pub(in crate::events::dom) struct Changes {
    disconnected: Vec<JsObject>,
    adopted: Vec<(JsObject, JsObject, JsObject)>,
    connected: Vec<(JsObject, bool)>,
}
pub(in crate::events::dom) fn changes(
    p: &JsObject,
    moving: &[JsObject],
    removed: &[JsObject],
    cx: &Context,
) -> Changes {
    let mut changes = Changes::default();
    if !active(cx) {
        return changes;
    }
    let connects = shadow::connected(p);
    for o in moving {
        let disconnects = shadow::connected(o);
        let docs = owner(o).zip(owner(p)).filter(|(a, b)| a != b);
        if !connects && !disconnects && docs.is_none() {
            continue;
        }
        for item in construction::tree(o) {
            let defined = get(&item, |n| n.custom.is_some());
            if defined {
                if disconnects {
                    changes.disconnected.push(item.clone());
                }
                if let Some((a, b)) = &docs {
                    changes.adopted.push((item.clone(), a.clone(), b.clone()))
                }
            }
            if connects {
                changes.connected.push((item, defined))
            }
        }
    }
    if connects {
        for o in removed {
            if !moving.contains(o) {
                changes.disconnected.extend(
                    construction::tree(o)
                        .into_iter()
                        .filter(|item| get(item, |n| n.custom.is_some())),
                );
            }
        }
    }
    changes
}
impl Changes {
    pub(in crate::events::dom) fn invoke(self, atomic: bool, cx: &mut Context) {
        if atomic {
            for (o, _) in self.connected {
                if let Some(def) = get(&o, |n| n.custom.clone()) {
                    if def.moved.is_some() {
                        call(&o, &def.moved, &[], cx)
                    } else {
                        call(&o, &def.disconnected, &[], cx);
                        call(&o, &def.connected, &[], cx);
                    }
                }
            }
            return;
        }
        for o in self.disconnected {
            if let Some(d) = get(&o, |n| n.custom.clone()) {
                call(&o, &d.disconnected, &[], cx)
            }
        }
        for (o, old, new) in self.adopted {
            if let Some(d) = get(&o, |n| n.custom.clone()) {
                call(&o, &d.adopted, &[old.into(), new.into()], cx)
            }
        }
        // Queue the reaction kind at insertion. A parent callback may
        // reinsert and upgrade the child before this entry is reached.
        for (o, defined) in self.connected {
            if defined {
                if let Some(def) = get(&o, |n| n.custom.clone()) {
                    call(&o, &def.connected, &[], cx)
                }
            } else {
                construction::try_upgrade(&o, cx)
            }
        }
    }
}
pub(in crate::events::dom) fn inserted(o: &JsObject, cx: &mut Context) {
    if !active(cx) || kind(o) != 1 || !shadow::connected(o) {
        return;
    }
    if let Some(def) = get(o, |n| n.custom.clone()) {
        call(o, &def.connected, &[], cx)
    } else {
        construction::try_upgrade(o, cx)
    }
}
