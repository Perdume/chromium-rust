// Blink CheckboxInputType and RadioInputType legacy pre-activation.
// The click handler must see the proposed checked state, even when it
// cancels the click. Roll back only after event propagation finishes.
use super::*;

pub(super) fn set(o: &JsObject, state: bool) {
    modify(o, |c| c.checked = Some(state));
    if state {
        reconcile(o, false)
    }
}
fn reconcile(o: &JsObject, insertion: bool) {
    if tag(o, "INPUT") && checked(o) && control_type(o) == "radio" {
        // Blink only registers inserted radios with a group scope when
        // connected or owned by a form. A direct checked assignment also
        // searches the disconnected subtree when there is no scope.
        if insertion && !shadow::connected(o) && form_of(o).is_none() {
            return;
        }
        for v in radio_group(o) {
            if v != *o && checked(&v) {
                modify(&v, |c| c.checked = Some(false))
            }
        }
    }
}
pub(in crate::events::dom) fn changed(o: &JsObject, key: &str) {
    if key == "checked" && !get(o, |n| n.control.as_ref().is_some_and(|c| c.checked_dirty)) {
        update(o, |n| {
            if let Some(c) = &mut n.control {
                c.checked = None
            }
        })
    }
    reconcile(o, true);
}
pub(in crate::events::dom) fn inserted(nodes: &[JsObject]) {
    // Keep the last checked default in tree order, even if several
    // members were parsed before they were linked to the same tree.
    for o in nodes.iter().rev() {
        reconcile(o, true)
    }
}
pub(in crate::events::dom) fn moved(nodes: &[JsObject]) {
    for o in nodes.iter().rev() {
        for child in descendants(o).collect::<Vec<_>>().iter().rev() {
            reconcile(child, true)
        }
        reconcile(o, true);
    }
}
pub(super) fn indeterminate(o: &JsObject) -> bool {
    get(o, |n| n.control.as_ref().is_some_and(|c| c.indeterminate))
}

pub(in crate::events) enum Activation {
    Checkbox(bool, bool),
    Radio(bool, Option<JsObject>),
    Button,
}

pub(in crate::events) fn before_click(o: &JsObject) -> Option<Activation> {
    if !o.downcast_ref::<Target>().is_some_and(|v| v.dom.is_some()) || submission::disabled_click(o)
    {
        return None;
    }
    if tag(o, "BUTTON") {
        return Some(Activation::Button);
    }
    if !tag(o, "INPUT") {
        return None;
    }
    let old = checked(o);
    Some(match control_type(o).as_str() {
        "checkbox" => {
            let mixed = indeterminate(o);
            modify(o, |c| {
                c.checked_dirty = true;
                c.indeterminate = false;
            });
            set(o, !old);
            Activation::Checkbox(old, mixed)
        }
        "radio" => {
            let previous = radio_group(o).into_iter().find(checked);
            modify(o, |c| c.checked_dirty = true);
            set(o, true);
            Activation::Radio(old, previous)
        }
        _ => Activation::Button,
    })
}
impl Activation {
    pub(in crate::events) fn finish(
        self,
        o: &JsObject,
        allowed: bool,
        trusted: bool,
        cx: &mut Context,
    ) -> JsResult<()> {
        match self {
            Self::Button => {
                if allowed {
                    submission::activate(o, trusted, cx)?
                }
                return Ok(());
            }
            Self::Checkbox(old, mixed) if !allowed => {
                modify(o, |c| c.indeterminate = mixed);
                set(o, old);
                return Ok(());
            }
            Self::Radio(_, previous) if !allowed => {
                if let Some(v) = previous {
                    if control_type(&v) == "radio"
                        && attr(&v, "name") == attr(o, "name")
                        && form_of(&v) == form_of(o)
                    {
                        set(&v, true)
                    }
                } else {
                    set(o, false)
                }
                return Ok(());
            }
            Self::Radio(old, _) if old == checked(o) => return Ok(()),
            _ => (),
        }
        if shadow::connected(o) {
            for name in ["input", "change"] {
                let mut event = Event::new(JsString::from(name), cx);
                event.bubbles = true;
                event.composed = name == "input";
                let e = Event::from_data(event, cx)?;
                dispatch(o, o, &e, true, cx)?;
            }
        }
        Ok(())
    }
}
