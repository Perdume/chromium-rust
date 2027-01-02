// Blink HTMLFormElement::ConstructEntryList, FormData::Create and each
// control's AppendToFormData. See upstream/NOTICES.
use super::*;
use crate::web_url::FormEntries;
use unicode_bidi::{BidiClass, bidi_class};

fn is_submitter(o: &JsObject) -> bool {
    (tag(o, "BUTTON") && control_type(o) == "submit")
        || (tag(o, "INPUT") && matches!(control_type(o).as_str(), "submit" | "image"))
}
fn submitter(form: &JsObject, arg: &JsValue, cx: &mut Context) -> JsResult<Option<JsObject>> {
    if arg.is_null_or_undefined() {
        return Ok(None);
    }
    let control = html_element(arg)?;
    if !is_submitter(&control) {
        return Err(invalid("Expected submit button"));
    }
    if form_of(&control).as_ref() != Some(form) {
        return Err(event::exception("NotFoundError", cx)?);
    }
    Ok(Some(control))
}

pub(crate) fn form_data(arg: &JsValue, button: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    let form = select::receiver(arg, "FORM", cx)?;
    let button = submitter(&form, button, cx)?;
    construct(&form, button.as_ref(), cx)
}

fn constructing(form: &JsObject) -> bool {
    get(form, |n| n.control.as_ref().is_some_and(|c| c.constructing))
}

fn construct(form: &JsObject, button: Option<&JsObject>, cx: &mut Context) -> JsResult<JsObject> {
    if constructing(form) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    modify(form, |c| c.constructing = true);
    let result = (|| {
        let mut entries = FormEntries::default();
        // The listed elements include image buttons (unlike form.elements).
        // Snapshot before dispatch. Listeners can change ownership and order.
        for o in associated(form) {
            if !disabled(&o) && !in_datalist(&o) {
                append(&mut entries, &o, Some(&o) == button, cx)?;
            }
        }
        let data = entries.into_object(cx)?;
        let event = payload::form_data(&data, cx)?;
        dispatch(form, form, &event, true, cx)?;
        Ok(data)
    })();
    modify(form, |c| c.constructing = false);
    result
}

fn direction(o: &JsObject, text: &str) -> String {
    let mut current = Some(o.clone());
    while let Some(v) = current {
        if let Some(dir) = attr(&v, "dir") {
            let dir = dir.to_std_string_lossy();
            match dir.to_ascii_lowercase().as_str() {
                "rtl" | "ltr" => return dir,
                "auto" => {
                    for ch in text.chars() {
                        match bidi_class(ch) {
                            BidiClass::L => return "ltr".into(),
                            BidiClass::R | BidiClass::AL => return "rtl".into(),
                            _ => (),
                        }
                    }
                    return "ltr".into();
                }
                _ => (),
            }
        } else if control_type(o) == "tel" {
            break;
        }
        current = parent(&v);
    }
    "ltr".into()
}
fn append(entries: &mut FormEntries, o: &JsObject, active: bool, cx: &mut Context) -> JsResult<()> {
    let name = attr(o, "name").unwrap_or_default().to_std_string_lossy();
    if tag(o, "INPUT") && control_type(o) == "image" {
        if active {
            let prefix = if name.is_empty() {
                String::new()
            } else {
                format!("{name}.")
            };
            // Script-activated image buttons have no pointer coordinates.
            entries.text(&format!("{prefix}x"), "0");
            entries.text(&format!("{prefix}y"), "0");
        }
        return Ok(());
    }
    if name.is_empty() {
        return Ok(());
    }
    if tag(o, "SELECT") {
        for option in select::items(o) {
            if get(&option, |n| n.selected) && !select::disabled(&option) {
                entries.text(&name, select::value(&option).to_std_string_lossy());
            }
        }
        return Ok(());
    }
    if tag(o, "BUTTON") {
        if active && is_submitter(o) {
            entries.text(&name, value(o).to_std_string_lossy())
        }
        return Ok(());
    }
    if !(tag(o, "INPUT") || tag(o, "TEXTAREA")) {
        return Ok(());
    }
    let t = control_type(o);
    match t.as_str() {
        "reset" | "button" => return Ok(()),
        "checkbox" | "radio" if !checked(o) => return Ok(()),
        "file" => return entries.empty_file(&name, cx),
        "hidden" if name.eq_ignore_ascii_case("_charset_") => {
            entries.text(&name, "UTF-8");
            return Ok(());
        }
        _ => (),
    }
    let text = value(o).to_std_string_lossy();
    if t != "submit" {
        entries.text(&name, text.as_str())
    }
    if matches!(
        t.as_str(),
        "text" | "textarea" | "url" | "search" | "email" | "password" | "tel" | "hidden" | "submit"
    ) && let Some(key) = attr(o, "dirname")
    {
        entries.text(&key.to_std_string_lossy(), direction(o, &text));
    }
    if t == "submit" && active {
        entries.text(
            &name,
            if has(o, "value") {
                text
            } else {
                "Submit".into()
            },
        );
    }
    Ok(())
}

fn connected(form: &JsObject) -> bool {
    shadow::connected(form)
}

// Direct submit skips both constraint validation and the submit event.
// Stop after constructing the entries until navigation owns form requests.
pub(super) fn submit(form: &JsObject, cx: &mut Context) -> JsResult<()> {
    if connected(form) && !constructing(form) {
        construct(form, None, cx)?;
    }
    Ok(())
}
pub(super) fn request_submit(form: &JsObject, arg: &JsValue, cx: &mut Context) -> JsResult<()> {
    run_submit(form, arg, false, cx)
}

fn run_submit(form: &JsObject, arg: &JsValue, trusted: bool, cx: &mut Context) -> JsResult<()> {
    let button = submitter(form, arg, cx)?;
    if !connected(form)
        || constructing(form)
        || get(form, |n| n.control.as_ref().is_some_and(|c| c.submitting))
    {
        return Ok(());
    }
    modify(form, |c| c.submitting = true);
    let result = (|| {
        if has(form, "novalidate")
            || button.as_ref().is_some_and(|s| has(s, "formnovalidate"))
            || check_form(form, cx)?
        {
            let event = payload::submit(button.clone(), cx)?;
            if dispatch(form, form, &event, true, cx)? && connected(form) {
                let override_attr = |key: &str| {
                    button
                        .as_ref()
                        .and_then(|o| attr(o, &format!("form{key}")))
                        .or_else(|| attr(form, key))
                        .unwrap_or_default()
                        .to_std_string_lossy()
                };
                let action = override_attr("action");
                let method = override_attr("method");
                let fields = construct(form, button.as_ref(), cx)?;
                if trusted
                    && connected(form)
                    && (method.is_empty() || method.eq_ignore_ascii_case("get"))
                {
                    let query = crate::web_url::form_query(&fields)?;
                    cx.host_defined_mut().get_mut::<State>().unwrap().form_get =
                        Some((action, query));
                }
            }
        }
        Ok(())
    })();
    modify(form, |c| c.submitting = false);
    result
}

fn is_control(o: &JsObject) -> bool {
    o.downcast_ref::<Target>().is_some_and(|t| t.dom.is_some()) && listed(o)
}
pub(crate) fn disabled_click(o: &JsObject) -> bool {
    is_control(o) && !tag(o, "OUTPUT") && !tag(o, "OBJECT") && disabled(o)
}
pub(crate) fn activates_form(o: &JsObject) -> bool {
    is_control(o)
        && (tag(o, "BUTTON") || tag(o, "INPUT"))
        && matches!(
            control_type(o).as_str(),
            "submit" | "reset" | "image" | "radio" | "checkbox"
        )
        && !disabled(o)
        && (matches!(control_type(o).as_str(), "checkbox" | "radio") || form_of(o).is_some())
}
pub(super) fn activate(o: &JsObject, trusted: bool, cx: &mut Context) -> JsResult<()> {
    if activates_form(o)
        && !matches!(control_type(o).as_str(), "checkbox" | "radio")
        && let Some(form) = form_of(o)
    {
        if control_type(o) == "reset" {
            select::reset_form(&form, cx)?
        } else {
            run_submit(&form, &o.clone().into(), trusted, cx)?
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires upstream/compare-entry-list.sh"]
fn blink_entry_list() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let cx = &mut realm.cx;
    let vectors =
        std::fs::read_to_string(std::env::var_os("BLINK_ENTRY_VECTORS").unwrap()).unwrap();
    let mut lines = vectors.lines();
    let controls =
        ["select", "button", "input", "input", "input", "input"].map(|t| element(t, None, cx));
    let list = &controls[0];
    set_attr(list, "multiple".into(), Some(JsString::default()));
    let options = ["first", "second"].map(|v| {
        let opt = element("option", None, cx);
        set_attr(&opt, "value".into(), Some(JsString::from(v)));
        edit::link(list, &opt);
        opt
    });
    for m in 0..4096usize {
        for (i, opt) in options.iter().enumerate() {
            update(opt, |n| n.selected = m & (64 << (2 * i)) != 0);
            set_attr(
                opt,
                "disabled".into(),
                (m & (128 << (2 * i)) != 0).then(JsString::default),
            );
        }
        let button = if m & 1024 != 0 { "submit" } else { "button" };
        let hidden = if m & 2048 != 0 { "_ChArSeT_" } else { "k" };
        let mut entries = FormEntries::default();
        for (o, (name, t, v, active)) in controls.iter().zip([
            ("k", "", "", false),
            ("action", button, "send", m & 3 == 1),
            ("k", "checkbox", "box", false),
            (hidden, "hidden", "hidden", false),
            ("action", "submit", "go", m & 3 == 2),
            ("point", "image", "", m & 3 == 3),
        ]) {
            for (key, raw) in [
                ("name", if m & 4 != 0 { name } else { "" }),
                ("type", t),
                ("value", v),
                ("dir", if m & 32 != 0 { "rtl" } else { "ltr" }),
            ] {
                set_attr(o, key.into(), Some(JsString::from(raw)));
            }
            set_attr(o, "checked".into(), (m & 8 != 0).then(JsString::default));
            set_attr(
                o,
                "dirname".into(),
                (m & 16 != 0).then_some(js_string!("direction")),
            );
            append(&mut entries, o, active, cx).unwrap();
        }
        let pairs = entries
            .text_pairs()
            .map(|(k, v)| format!("{k}={v};"))
            .collect::<String>();
        assert_eq!(pairs, lines.next().unwrap(), "mask {m}");
    }
    assert!(lines.next().is_none())
}

pub(crate) fn implicit_submit(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    if !tag(o, "INPUT") || disabled(o) {
        return Ok(());
    }
    let Some(form) = form_of(o) else {
        return Ok(());
    };
    let list = associated(&form);
    if let Some(button) = list.iter().find(|v| is_submitter(v)) {
        click(button, true, cx)?;
    } else if list
        .iter()
        .filter(|v| {
            tag(v, "INPUT")
                && matches!(
                    control_type(v).as_str(),
                    "text"
                        | "search"
                        | "tel"
                        | "url"
                        | "email"
                        | "password"
                        | "number"
                        | "date"
                        | "month"
                        | "week"
                        | "time"
                        | "datetime-local"
                )
        })
        .count()
        <= 1
    {
        run_submit(&form, &JsValue::null(), true, cx)?;
    }
    Ok(())
}
pub(crate) fn edit_value(o: &JsObject, text: &str, cx: &mut Context) -> JsResult<()> {
    if !(tag(o, "INPUT") || tag(o, "TEXTAREA")) || disabled(o) || read_only(o) {
        return Ok(());
    }
    if value(o) == text {
        return Ok(());
    }
    modify(o, |c| c.value = Some(JsString::from(text)));
    let mut event = Event::new(js_string!("input"), cx);
    event.bubbles = true;
    event.composed = true;
    let e = Event::from_data(event, cx)?;
    dispatch(o, o, &e, true, cx)?;
    Ok(())
}
