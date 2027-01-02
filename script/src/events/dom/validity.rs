// Blink html/forms/{listed_element,validity_state,html_form_element}.cc.
// See upstream/NOTICES. Compute flags from the current tree so moves,
// changes of form owner and legend insertion cannot leave stale flags.
use super::*;
pub(super) mod checkable;
mod limits;
pub(super) mod submission;
use limits::{limits, pattern_mismatch};
use select::{form_of, has, tag};

#[derive(Trace, Finalize, Default)]
pub(super) struct Control {
    custom: JsString,
    state: Option<JsObject>,
    value: Option<JsString>,
    checked: Option<bool>,
    checked_dirty: bool,
    indeterminate: bool,
    submitting: bool,
    constructing: bool,
}

fn modify(o: &JsObject, f: impl FnOnce(&mut Control)) {
    update(o, |n| f(n.control.get_or_insert_with(Box::default)));
}
fn custom(o: &JsObject) -> JsString {
    get(o, |n| {
        n.control
            .as_ref()
            .map(|c| c.custom.clone())
            .unwrap_or_default()
    })
}

fn normalize(text: JsString, single: bool) -> JsString {
    let mut units = Vec::with_capacity(text.len());
    let mut prev = 0;
    for u in text.iter() {
        if u == 13 || u == 10 {
            if !single && !(prev == 13 && u == 10) {
                units.push(10)
            }
        } else {
            units.push(u)
        }
        prev = u;
    }
    JsString::from(units.as_slice())
}

fn control_type(o: &JsObject) -> String {
    if tag(o, "TEXTAREA") {
        return "textarea".into();
    }
    if tag(o, "FIELDSET") {
        return "fieldset".into();
    }
    if tag(o, "OUTPUT") {
        return "output".into();
    }
    let t = attr(o, "type")
        .unwrap_or_default()
        .to_std_string_lossy()
        .to_ascii_lowercase();
    if tag(o, "BUTTON") {
        return match t.as_str() {
            "button" | "reset" | "submit" => t,
            _ if has(o, "command") || has(o, "commandfor") => "button".into(),
            _ => "submit".into(),
        };
    }
    match t.as_str() {
        "hidden" | "search" | "tel" | "url" | "email" | "password" | "date" | "month" | "week"
        | "time" | "datetime-local" | "number" | "range" | "color" | "checkbox" | "radio"
        | "file" | "submit" | "image" | "reset" | "button" => t,
        _ => "text".into(),
    }
}

fn disabled(o: &JsObject) -> bool {
    if tag(o, "OPTION") {
        return select::disabled(o);
    }
    if has(o, "disabled") {
        return true;
    }
    if tag(o, "OPTGROUP") {
        return false;
    }
    let mut child = o.clone();
    while let Some(p) = parent(&child) {
        if tag(&p, "FIELDSET")
            && has(&p, "disabled")
            && children(&p).into_iter().find(|v| tag(v, "LEGEND")).as_ref() != Some(&child)
        {
            return true;
        }
        child = p;
    }
    false
}

fn supports_required(o: &JsObject) -> bool {
    tag(o, "SELECT")
        || tag(o, "TEXTAREA")
        || (tag(o, "INPUT")
            && !matches!(
                control_type(o).as_str(),
                "hidden" | "range" | "color" | "submit" | "reset" | "button" | "image"
            ))
}
fn read_only(o: &JsObject) -> bool {
    // TextControlElement overrides ReadOnlyPreventsConstraintValidation
    // for all input states, including those without a read-only UI.
    has(o, "readonly") && (tag(o, "INPUT") || tag(o, "TEXTAREA"))
}

fn candidate(o: &JsObject) -> bool {
    let eligible = if tag(o, "BUTTON") {
        control_type(o) == "submit"
    } else if tag(o, "INPUT") {
        !matches!(control_type(o).as_str(), "button" | "reset" | "hidden")
    } else {
        tag(o, "TEXTAREA") || tag(o, "SELECT")
    };
    if !eligible || disabled(o) || read_only(o) {
        return false;
    }
    !in_datalist(o)
}
fn in_datalist(o: &JsObject) -> bool {
    let mut current = parent(o);
    while let Some(p) = current {
        if tag(&p, "DATALIST") {
            return true;
        }
        current = parent(&p);
    }
    false
}

pub(super) fn listed(o: &JsObject) -> bool {
    [
        "INPUT", "BUTTON", "FIELDSET", "OUTPUT", "SELECT", "TEXTAREA", "OBJECT",
    ]
    .iter()
    .any(|t| tag(o, t))
}
fn associated(o: &JsObject) -> Vec<JsObject> {
    descendants(&root(o))
        .filter(|v| listed(v) && form_of(v).as_ref() == Some(o))
        .collect()
}
pub(super) fn controls(o: &JsObject) -> Vec<JsObject> {
    if tag(o, "FORM") {
        associated(o)
            .into_iter()
            .filter(|v| !(tag(v, "INPUT") && control_type(v) == "image"))
            .collect()
    } else {
        descendants(o).filter(listed).collect()
    }
}
pub(super) fn reset(form: &JsObject) {
    let members = controls(form);
    for v in &members {
        update(v, |n| {
            if let Some(c) = &mut n.control {
                c.value = None;
                c.checked = None;
                c.checked_dirty = false;
            }
        });
    }
    checkable::inserted(&members);
}
fn checked(o: &JsObject) -> bool {
    get(o, |n| n.control.as_ref().and_then(|c| c.checked)).unwrap_or_else(|| has(o, "checked"))
}
fn radio_group(o: &JsObject) -> Vec<JsObject> {
    let Some(name) = attr(o, "name").filter(|s| !s.is_empty()) else {
        return vec![o.clone()];
    };
    let owner = form_of(o);
    let root = root(o);
    std::iter::once(root.clone())
        .chain(descendants(&root))
        .filter(|v| {
            tag(v, "INPUT")
                && control_type(v) == "radio"
                && attr(v, "name").as_ref() == Some(&name)
                && form_of(v) == owner
        })
        .collect()
}

fn default_value(o: &JsObject) -> JsString {
    if tag(o, "TEXTAREA") {
        let mut units = vec![];
        for c in children(o).into_iter().filter(|c| kind(c) == 3) {
            get(&c, |n| units.extend(n.text.iter()));
        }
        JsString::from(units.as_slice())
    } else {
        attr(o, "value").unwrap_or_default()
    }
}
fn value(o: &JsObject) -> JsString {
    let t = control_type(o);
    if matches!(t.as_str(), "checkbox" | "radio") {
        return attr(o, "value").unwrap_or(js_string!("on"));
    }
    if t == "file" {
        return JsString::default();
    }
    let v = get(o, |n| n.control.as_ref().and_then(|c| c.value.clone()))
        .unwrap_or_else(|| default_value(o));
    match t.as_str() {
        "number" | "week" | "month" | "date" | "time" | "datetime-local"
            if limits::parse(&t, &v.to_std_string_lossy()).is_none() =>
        {
            JsString::default()
        }
        "textarea" => normalize(v, false),
        "text" | "search" | "password" | "tel" => normalize(v, true),
        "email" | "url" => normalize(v, true).trim().to_owned(),
        _ => v,
    }
}

fn placeholder(o: &JsObject) -> bool {
    if has(o, "multiple") || select::size(o) > 1 {
        return false;
    }
    // GetListItems also contains hr and optgroup, unlike options.
    let mut stack = children(o);
    stack.reverse();
    while let Some(v) = stack.pop() {
        if tag(&v, "OPTION") {
            return select::value(&v).is_empty();
        }
        if tag(&v, "OPTGROUP") || tag(&v, "HR") {
            return false;
        }
        if !tag(&v, "DATALIST") && !tag(&v, "SELECT") {
            stack.extend(children(&v).into_iter().rev())
        }
    }
    false
}
fn missing(o: &JsObject) -> bool {
    if tag(o, "INPUT") && control_type(o) == "radio" {
        if attr(o, "name").is_none_or(|s| s.is_empty()) {
            return false;
        }
        let group = radio_group(o);
        return group.iter().any(|r| has(r, "required")) && !group.iter().any(checked);
    }
    if !has(o, "required") || !supports_required(o) {
        return false;
    }
    if tag(o, "SELECT") {
        let index = select::selected_index(&select::items(o));
        return index < 0 || (index == 0 && placeholder(o));
    }
    if control_type(o) == "file" {
        return value(o).is_empty();
    }
    if control_type(o) == "checkbox" {
        return !checked(o);
    }
    !disabled(o) && !read_only(o) && value(o).is_empty()
}
fn type_mismatch(o: &JsObject) -> bool {
    if !tag(o, "INPUT") {
        return false;
    }
    let t = control_type(o);
    if !matches!(t.as_str(), "email" | "url") {
        return false;
    }
    let s = value(o).to_std_string_lossy();
    if s.is_empty() {
        return false;
    }
    if t == "url" {
        return url::Url::parse(&s).is_err();
    }
    let valid_mail = |s: &str| {
        let Some((user, domain)) = s.split_once('@') else {
            return false;
        };
        !user.is_empty()
            && user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b))
            && domain.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
    };
    if has(o, "multiple") {
        !s.split(',').all(|item| valid_mail(item.trim_ascii()))
    } else {
        !valid_mail(&s)
    }
}
fn valid(o: &JsObject) -> bool {
    custom(o).is_empty()
        && !missing(o)
        && !type_mismatch(o)
        && !pattern_mismatch(o)
        && limits(o).valid()
}
fn message(o: &JsObject) -> JsString {
    if !candidate(o) {
        return JsString::default();
    }
    let error = custom(o);
    if !error.is_empty() {
        return error;
    }
    if missing(o) {
        if tag(o, "SELECT") {
            return js_string!("Please select an item in the list.");
        }
        return JsString::from(match control_type(o).as_str() {
            "checkbox" => "Please check this box if you want to proceed.",
            "radio" => "Please select one of these options.",
            "file" => "Please select a file.",
            _ => "Please fill out this field.",
        });
    }
    if pattern_mismatch(o) {
        return js_string!("Please match the requested format.");
    }
    let range = limits(o);
    if range.under || range.over {
        return js_string!("Value is outside the allowed range.");
    }
    if range.mismatch {
        return js_string!("Please enter a valid value.");
    }
    if type_mismatch(o) {
        return if control_type(o) == "url" {
            js_string!("Please enter a URL.")
        } else {
            js_string!("Please enter an email address.")
        };
    }
    JsString::default()
}

fn validity(o: &JsObject) -> Option<bool> {
    if tag(o, "FORM") || tag(o, "FIELDSET") {
        Some(
            (if tag(o, "FORM") {
                associated(o)
            } else {
                controls(o)
            })
            .iter()
            .all(|v| !candidate(v) || valid(v)),
        )
    } else {
        candidate(o).then(|| valid(o))
    }
}
pub(super) fn style_state(o: &JsObject) -> serde_json::Value {
    let status = validity(o);
    let disableable = !tag(o, "FORM") && !tag(o, "OBJECT") && !tag(o, "OUTPUT");
    let inactive = disableable && disabled(o);
    let accepts_required = supports_required(o);
    let required = accepts_required && has(o, "required");
    serde_json::json!([
        status == Some(true),
        status == Some(false),
        inactive,
        disableable && !inactive,
        required,
        accepts_required && !required,
        matches(o, "checked"),
        matches(o, "indeterminate")
    ])
}

pub(super) fn matches(o: &JsObject, key: &str) -> bool {
    match key {
        "valid" | "invalid" => validity(o) == Some(key == "valid"),
        "disabled" | "enabled" => {
            ((listed(o) && !tag(o, "OUTPUT") && !tag(o, "OBJECT"))
                || tag(o, "OPTION")
                || tag(o, "OPTGROUP"))
                && disabled(o) == (key == "disabled")
        }
        "required" | "optional" => {
            supports_required(o) && has(o, "required") == (key == "required")
        }
        "indeterminate" if tag(o, "INPUT") => match control_type(o).as_str() {
            "checkbox" => checkable::indeterminate(o),
            "radio" => !radio_group(o).iter().any(checked),
            _ => false,
        },
        "checked" => {
            (tag(o, "OPTION") && get(o, |n| n.selected))
                || (tag(o, "INPUT")
                    && matches!(control_type(o).as_str(), "checkbox" | "radio")
                    && checked(o))
        }
        _ => false,
    }
}

#[derive(Trace, Finalize, JsData)]
struct ValidityState(JsObject);
impl Class for ValidityState {
    const NAME: &'static str = "ValidityState";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for key in [
            "valid",
            "valueMissing",
            "customError",
            "typeMismatch",
            "tooLong",
            "tooShort",
            "rangeOverflow",
            "rangeUnderflow",
            "stepMismatch",
            "patternMismatch",
            "badInput",
        ] {
            let f = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |v, _, _| {
                    let t = v.as_object().ok_or_else(|| invalid("Illegal invocation"))?;
                    let o = t
                        .downcast_ref::<Self>()
                        .ok_or_else(|| invalid("Illegal invocation"))?
                        .0
                        .clone();
                    Ok(match key {
                        "valid" => valid(&o),
                        "valueMissing" => missing(&o),
                        "customError" => !custom(&o).is_empty(),
                        "typeMismatch" => type_mismatch(&o),
                        "patternMismatch" => pattern_mismatch(&o),
                        "rangeOverflow" => limits(&o).over,
                        "rangeUnderflow" => limits(&o).under,
                        "stepMismatch" => limits(&o).mismatch,
                        _ => false,
                    }
                    .into())
                }),
            )
            .name(format!("get {key}"))
            .build();
            class.accessor(JsString::from(key), Some(f), None, ACCESS);
        }
        class.property(
            boa_engine::JsSymbol::to_string_tag(),
            js_string!("ValidityState"),
            Attribute::CONFIGURABLE,
        );
        Ok(())
    }
}

fn check(o: &JsObject, cx: &mut Context) -> JsResult<bool> {
    if !candidate(o) || valid(o) {
        return Ok(true);
    }
    let mut event = Event::new(js_string!("invalid"), cx);
    event.cancelable = true;
    let e = Event::from_data(event, cx)?;
    dispatch(o, o, &e, true, cx)?;
    Ok(false)
}
fn check_form(o: &JsObject, cx: &mut Context) -> JsResult<bool> {
    // Handlers may change ownership or remove later controls. Blink snapshots
    // the list, tests ownership on both sides of each event and visits all.
    let mut ok = true;
    for v in associated(o) {
        if form_of(&v).as_ref() == Some(o) && !check(&v, cx)? && form_of(&v).as_ref() == Some(o) {
            ok = false;
        }
    }
    Ok(ok)
}
fn read(o: &JsObject, key: &str, cx: &mut Context) -> JsResult<JsValue> {
    Ok(match key {
        "form" => nullable(form_of(o)),
        "type" => JsString::from(control_type(o)).into(),
        "name" | "pattern" | "min" | "max" | "step" => attr(o, key).unwrap_or_default().into(),
        "checked" => checked(o).into(),
        "indeterminate" => checkable::indeterminate(o).into(),
        "dirName" => attr(o, "dirname").unwrap_or_default().into(),
        "defaultChecked" => has(o, "checked").into(),
        "value" => value(o).into(),
        "defaultValue" => default_value(o).into(),
        "validationMessage" => message(o).into(),
        "willValidate" => candidate(o).into(),
        "validity" => {
            if let Some(s) = get(o, |n| n.control.as_ref().and_then(|c| c.state.clone())) {
                return Ok(s.into());
            }
            let s = ValidityState::from_data(ValidityState(o.clone()), cx)?;
            modify(o, |c| c.state = Some(s.clone()));
            s.into()
        }
        "elements" => lists::controls(o, cx)?,
        "length" => controls(o).len().into(),
        _ => has(o, &key.to_ascii_lowercase()).into(),
    })
}
fn write(o: &JsObject, key: &str, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    match key {
        "checked" => {
            modify(o, |c| c.checked_dirty = true);
            checkable::set(o, v.to_boolean());
        }
        "indeterminate" => modify(o, |c| c.indeterminate = v.to_boolean()),
        "dirName" => change_attr(o, "dirname".into(), Some(v.to_string(cx)?), cx)?,
        "defaultValue" if tag(o, "TEXTAREA") => {
            return super::write(o, "textContent", &v.to_string(cx)?.into(), cx);
        }
        "value" if !tag(o, "BUTTON") => {
            let text = if v.is_null() {
                JsString::default()
            } else {
                v.to_string(cx)?
            };
            match control_type(o).as_str() {
                "checkbox" | "radio" | "reset" | "button" | "hidden" | "image" | "submit" => {
                    change_attr(o, "value".into(), Some(text), cx)?
                }
                "file" if !text.is_empty() => {
                    return Err(event::exception("InvalidStateError", cx)?);
                }
                _ => modify(o, |c| c.value = Some(text)),
            }
        }
        "type" | "name" | "value" | "defaultValue" | "pattern" | "min" | "max" | "step" => {
            let k = if key == "defaultValue" { "value" } else { key };
            change_attr(o, k.into(), Some(v.to_string(cx)?), cx)?
        }
        _ => {
            let k = if key == "defaultChecked" {
                "checked".into()
            } else {
                key.to_ascii_lowercase()
            };
            change_attr(o, k, v.to_boolean().then(JsString::default), cx)?
        }
    }
    Ok(JsValue::undefined())
}

pub(super) fn install(
    element: &JsObject,
    select_proto: &JsObject,
    form: &JsObject,
    cx: &mut Context,
) -> JsResult<BTreeMap<&'static str, JsObject>> {
    cx.register_global_class::<ValidityState>()?;
    let mut protos = BTreeMap::new();
    for (which, name) in [
        ("INPUT", "HTMLInputElement"),
        ("TEXTAREA", "HTMLTextAreaElement"),
        ("BUTTON", "HTMLButtonElement"),
        ("OUTPUT", "HTMLOutputElement"),
        ("FIELDSET", "HTMLFieldSetElement"),
        ("OBJECT", "HTMLObjectElement"),
        ("FORM", "HTMLFormElement"),
        ("SELECT", "HTMLSelectElement"),
    ] {
        let proto = match which {
            "FORM" => form,
            "SELECT" => select_proto,
            _ => protos
                .entry(which)
                .or_insert(prototype(name, 1, element, cx)?),
        };
        let mut fields = vec![];
        let mut methods = vec![("checkValidity", 0), ("reportValidity", 0)];
        if which == "FORM" {
            fields.extend(["elements", "length", "noValidate", "name"]);
            methods.extend([("requestSubmit", 0), ("submit", 0)]);
        } else {
            fields.extend(["willValidate", "validity", "validationMessage"]);
            methods.push(("setCustomValidity", 1));
            if which != "SELECT" {
                fields.extend(["name", "form"]);
                if which != "OBJECT" {
                    fields.push("type")
                }
                if !matches!(which, "OUTPUT" | "OBJECT") {
                    fields.push("disabled")
                }
            }
            if matches!(which, "INPUT" | "TEXTAREA") {
                fields.extend(["required", "readOnly", "defaultValue", "value", "dirName"])
            }
            if matches!(which, "INPUT" | "BUTTON") {
                fields.push("formNoValidate")
            }
            match which {
                "BUTTON" => fields.push("value"),
                "INPUT" => fields.extend([
                    "checked",
                    "defaultChecked",
                    "indeterminate",
                    "multiple",
                    "pattern",
                    "min",
                    "max",
                    "step",
                ]),
                "FIELDSET" => fields.push("elements"),
                _ => (),
            }
        }
        for key in fields {
            let get = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure(move |v, _, cx| {
                    read(&select::receiver(v, which, cx)?, key, cx)
                }),
            )
            .name(format!("get {key}"))
            .build();
            let mut desc = PropertyDescriptor::builder()
                .get(get)
                .enumerable(true)
                .configurable(true);
            if !matches!(
                key,
                "form" | "length" | "willValidate" | "validity" | "validationMessage" | "elements"
            ) && (key != "type" || matches!(which, "BUTTON" | "INPUT"))
            {
                let set = FunctionObjectBuilder::new(
                    cx.realm(),
                    NativeFunction::from_copy_closure(move |v, args, cx| {
                        write(
                            &select::receiver(v, which, cx)?,
                            key,
                            args.get_or_undefined(0),
                            cx,
                        )
                    }),
                )
                .name(format!("set {key}"))
                .length(1)
                .build();
                desc = desc.set(set);
            }
            proto.define_property_or_throw(JsString::from(key), desc, cx)?;
        }
        for (key, len) in methods {
            let f = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure(move |v, args, cx| {
                    let o = select::receiver(v, which, cx)?;
                    match key {
                        "setCustomValidity" => {
                            let error = normalize(required(args, 0)?.to_string(cx)?, false);
                            modify(&o, |c| c.custom = error);
                        }
                        "requestSubmit" => {
                            submission::request_submit(&o, args.get_or_undefined(0), cx)?
                        }
                        "submit" => submission::submit(&o, cx)?,
                        _ if which == "FORM" => return Ok(check_form(&o, cx)?.into()),
                        _ => return Ok(check(&o, cx)?.into()),
                    }
                    Ok(JsValue::undefined())
                }),
            )
            .name(key)
            .length(len)
            .build();
            proto.create_data_property_or_throw(JsString::from(key), f, cx)?;
        }
    }
    Ok(protos)
}

// Limited to connected HTML controls. A focus handler can synchronously
// transfer focus again, so never carry a mutable document borrow into JS.
pub(super) fn focused(doc: &JsObject) -> Option<JsObject> {
    get(doc, |n| n.focused.clone()).filter(|v| shadow::including_root(v) == *doc)
}
pub(super) fn focus(o: &JsObject, enter: bool, cx: &mut Context) -> JsResult<JsValue> {
    let Some(doc) = owner(o).filter(|d| shadow::including_root(o) == *d) else {
        return Ok(JsValue::undefined());
    };
    let old = focused(&doc);
    if (old.as_ref() == Some(o)) == enter
        || (enter
            && (disabled(o)
                || (!listed(o) && !has(o, "tabindex"))
                || tag(o, "INPUT") && control_type(o) == "hidden"))
    {
        return Ok(JsValue::undefined());
    }
    let fire = |v: &JsObject, key: &str, cx: &mut Context| -> JsResult<()> {
        let mut event = Event::new(JsString::from(key), cx);
        event.bubbles = matches!(key, "focusin" | "focusout");
        event.composed = true;
        let e = Event::from_data(event, cx)?;
        dispatch(v, v, &e, true, cx)?;
        Ok(())
    };
    update(&doc, |n| n.focused = None);
    if let Some(v) = old {
        fire(&v, "blur", cx)?;
        fire(&v, "focusout", cx)?
    }
    if enter && focused(&doc).is_none() && shadow::including_root(o) == doc {
        update(&doc, |n| n.focused = Some(o.clone()));
        fire(o, "focus", cx)?;
        if focused(&doc).as_ref() == Some(o) {
            fire(o, "focusin", cx)?
        }
    }
    Ok(JsValue::undefined())
}

#[test]
#[ignore = "requires upstream/compare-validity.sh"]
fn blink_validity() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let cx = &mut realm.cx;
    let data = std::fs::read(std::env::var_os("BLINK_VALIDITY_VECTORS").unwrap()).unwrap();
    assert_eq!(data.len(), 1024);
    for (m, want) in data.into_iter().enumerate() {
        let s = element("select", None, cx);
        for (key, bit) in [("multiple", 1), ("required", 2), ("disabled", 4)] {
            set_attr(&s, key.into(), (m & bit != 0).then(JsString::default));
        }
        set_attr(
            &s,
            "size".into(),
            Some(JsString::from(((m >> 4) & 3).to_string())),
        );
        if m & 8 != 0 {
            modify(&s, |c| c.custom = js_string!("custom"))
        }
        if m & 64 != 0 {
            edit::link(&s, &element("hr", None, cx))
        }
        for bit in [256, 512] {
            let option = element("option", None, cx);
            if bit == 256 && m & 128 != 0 {
                set_attr(&option, "value".into(), Some(js_string!("value")))
            }
            edit::link(&s, &option);
            update(&option, |n| n.selected = m & bit != 0);
        }
        let msg = message(&s);
        let flags = [
            missing(&s),
            !custom(&s).is_empty(),
            valid(&s),
            placeholder(&s),
            msg == "custom",
            msg == "Please select an item in the list.",
        ];
        let got = flags.iter().rev().fold(0u8, |a, b| a * 2 + u8::from(*b));
        assert_eq!(got, want, "mask {m}");
    }
}

pub(super) fn clone_values(o: &JsObject) -> Option<Box<Control>> {
    if !(tag(o, "INPUT") || tag(o, "TEXTAREA")) {
        return None;
    }
    get(o, |n| {
        n.control.as_ref().map(|c| {
            Box::new(Control {
                checked: c.checked,
                checked_dirty: c.checked_dirty,
                indeterminate: c.indeterminate,
                value: c.value.clone(),
                custom: JsString::default(),
                state: None,
                submitting: false,
                constructing: false,
            })
        })
    })
}
