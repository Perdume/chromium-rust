// Blink HTMLSelectElement, HTMLOptionElement and OptionList.
// See upstream/NOTICES and the corresponding headers in html/forms.
use super::*;

pub(super) fn tag(o: &JsObject, name: &str) -> bool {
    get(o, |n| {
        n.kind == 1
            && n.html()
            && if n.qualified.is_none() {
                n.name == name
            } else {
                n.local_name() == name.to_ascii_lowercase().as_str()
            }
    })
}
pub(super) fn has(o: &JsObject, key: &str) -> bool {
    attr(o, key).is_some()
}
pub(super) fn size(o: &JsObject) -> u32 {
    attr(o, "size")
        .and_then(|s| s.to_std_string_lossy().trim().parse::<u32>().ok())
        .unwrap_or(0)
}

// OptionList does not descend into another select, an option, datalist,
// hr, or an optgroup inside another optgroup.
fn walk(roots: Vec<JsObject>, in_group: bool) -> Vec<JsObject> {
    let mut stack = roots
        .into_iter()
        .rev()
        .map(|o| (o, in_group))
        .collect::<Vec<_>>();
    let mut list = vec![];
    while let Some((o, group)) = stack.pop() {
        if kind(&o) != 1 {
            continue;
        }
        if tag(&o, "OPTION") {
            list.push(o);
            continue;
        }
        let next = tag(&o, "OPTGROUP");
        if (group && next) || tag(&o, "HR") || tag(&o, "DATALIST") || tag(&o, "SELECT") {
            continue;
        }
        stack.extend(children(&o).into_iter().rev().map(|o| (o, group || next)));
    }
    list
}
pub(super) fn items(o: &JsObject) -> Vec<JsObject> {
    walk(children(o), false)
}
fn container(mut current: Option<JsObject>) -> Option<(JsObject, bool)> {
    let mut group = false;
    while let Some(o) = current {
        if tag(&o, "SELECT") {
            return Some((o, group));
        }
        if tag(&o, "OPTION") || tag(&o, "HR") || tag(&o, "DATALIST") {
            break;
        }
        if tag(&o, "OPTGROUP") {
            if group {
                break;
            }
            group = true;
        }
        current = parent(&o);
    }
    None
}
fn select_of(option: &JsObject) -> Option<JsObject> {
    container(parent(option)).map(|p| p.0)
}
pub(super) fn form_of(select: &JsObject) -> Option<JsObject> {
    if let Some(id) = attr(select, "form")
        && shadow::connected(select)
    {
        if id.is_empty() {
            return None;
        }
        return descendants(&root(select))
            .find(|o| attr(o, "id").as_ref() == Some(&id))
            .filter(|o| tag(o, "FORM"));
    }
    let mut p = parent(select);
    while let Some(o) = p {
        if tag(&o, "FORM") {
            return Some(o);
        }
        p = parent(&o);
    }
    None
}
fn selected(o: &JsObject) -> bool {
    get(o, |n| n.selected)
}
pub(super) fn disabled(o: &JsObject) -> bool {
    if has(o, "disabled") {
        return true;
    }
    let mut p = parent(o);
    while let Some(v) = p {
        if tag(&v, "OPTGROUP") {
            return has(&v, "disabled");
        }
        if tag(&v, "SELECT") {
            break;
        }
        p = parent(&v);
    }
    false
}
pub(super) fn selected_index(list: &[JsObject]) -> i32 {
    list.iter().position(selected).map_or(-1, |i| i as i32)
}
fn choose(list: &[JsObject], target: Option<&JsObject>, dirty: bool) {
    for o in list {
        update(o, |n| {
            n.selected = target == Some(o);
            if dirty && n.selected {
                n.selection_dirty = true;
            }
        });
    }
}
fn reset_default(select: &JsObject) {
    if has(select, "multiple") {
        return;
    }
    let list = items(select);
    let target = list.iter().rev().find(|o| selected(o)).or_else(|| {
        if size(select) <= 1 {
            list.iter().find(|o| !disabled(o))
        } else {
            None
        }
    });
    choose(&list, target, false);
}
fn set_selected(o: &JsObject, state: bool, binding: bool) {
    let old = selected(o);
    let select = select_of(o);
    if old != state {
        update(o, |n| n.selected = state);
        if let Some(s) = &select
            && !has(s, "multiple")
        {
            if state {
                choose(&items(s), Some(o), false);
            } else {
                reset_default(s);
            }
        }
    }
    // Blink leaves a no-op assignment clean on an owned option.
    if binding && (select.is_none() || selected(o) != old) {
        update(o, |n| n.selection_dirty = true);
    }
}
pub(super) fn attribute(o: &JsObject, key: &str, presence_changed: bool) {
    if key == "selected" && presence_changed && tag(o, "OPTION") && !get(o, |n| n.selection_dirty) {
        set_selected(o, has(o, key), false);
    } else if tag(o, "SELECT") && (key == "size" || key == "multiple" && presence_changed) {
        if key == "multiple" && !has(o, key) {
            let list = items(o);
            if let Some(first) = list.iter().find(|v| selected(v)) {
                choose(&list, Some(first), false);
                return;
            }
        }
        reset_default(o);
    }
}
pub(super) fn parsed(nodes: &[JsObject]) {
    validity::checkable::inserted(nodes);
    for o in nodes {
        if tag(o, "OPTION") {
            let state = has(o, "selected");
            update(o, |n| n.selected = state);
        }
    }
    for o in nodes {
        if tag(o, "SELECT") {
            reset_default(o);
        }
    }
}
pub(super) fn changed(p: &JsObject, added: &[JsObject], removed: &[JsObject]) {
    if added.is_empty() && removed.is_empty() {
        return;
    }
    let Some((s, group)) = container(Some(p.clone())) else {
        return;
    };
    if has(&s, "multiple") {
        return;
    }
    let incoming = walk(added.to_vec(), group);
    if let Some(target) = incoming.iter().rev().find(|o| selected(o)) {
        choose(&items(&s), Some(target), false);
    } else if !walk(removed.to_vec(), group).is_empty() || incoming.iter().any(|o| !disabled(o)) {
        reset_default(&s);
    }
}

fn text(option: &JsObject) -> JsString {
    let mut stack = children(option);
    stack.reverse();
    let mut units = Vec::new();
    let mut space = false;
    while let Some(o) = stack.pop() {
        if matches!(kind(&o), 3 | 4) {
            for c in get(&o, |n| n.text.clone()).iter() {
                if matches!(c, 9 | 10 | 12 | 13 | 32) {
                    space = !units.is_empty();
                    continue;
                }
                if space {
                    units.push(32);
                    space = false;
                }
                units.push(c);
            }
        } else if !tag(&o, "SCRIPT")
            && !get(&o, |n| {
                n.namespace
                    .as_ref()
                    .is_some_and(|ns| ns == "http://www.w3.org/2000/svg")
                    && n.local_name() == "script"
            })
        {
            stack.extend(children(&o).into_iter().rev());
        }
    }
    JsString::from(units.as_slice())
}
pub(super) fn value(option: &JsObject) -> JsString {
    attr(option, "value").unwrap_or_else(|| text(option))
}
fn read(o: &JsObject, key: &str, cx: &mut Context) -> JsResult<JsValue> {
    Ok(match key {
        "options" | "selectedOptions" => lists::options(o, key == "selectedOptions", cx)?,
        "selectedIndex" => selected_index(&items(o)).into(),
        "length" => items(o).len().into(),
        "value" if tag(o, "SELECT") => items(o)
            .iter()
            .find(|o| selected(o))
            .map(value)
            .unwrap_or_default()
            .into(),
        "value" => value(o).into(),
        "label" if tag(o, "OPTION") => attr(o, "label").unwrap_or_else(|| text(o)).into(),
        "text" => text(o).into(),
        "selected" => selected(o).into(),
        "defaultSelected" => has(o, "selected").into(),
        "multiple" | "disabled" | "required" => has(o, key).into(),
        "type" => JsString::from(if has(o, "multiple") {
            "select-multiple"
        } else {
            "select-one"
        })
        .into(),
        "size" => size(o).into(),
        "index" => select_of(o)
            .and_then(|s| items(&s).iter().position(|v| v == o))
            .unwrap_or(0)
            .into(),
        "form" => nullable(if tag(o, "OPTION") {
            select_of(o).and_then(|s| form_of(&s))
        } else {
            form_of(o)
        }),
        _ => attr(o, key).unwrap_or_default().into(),
    })
}
fn write(o: &JsObject, key: &str, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    match key {
        "selectedIndex" => {
            let index = v.to_i32(cx)? as usize;
            let list = items(o);
            choose(&list, list.get(index), true);
        }
        "length" => set_length(o, v.to_u32(cx)? as usize, cx)?,
        "value" if tag(o, "SELECT") => {
            let input = v.to_string(cx)?;
            let list = items(o);
            let target = list.iter().find(|v| value(v) == input);
            choose(&list, target, true);
        }
        "selected" => set_selected(o, v.to_boolean(), true),
        "multiple" | "disabled" | "required" | "defaultSelected" => {
            let name = if key == "defaultSelected" {
                "selected"
            } else {
                key
            };
            change_attr(o, name.into(), v.to_boolean().then(JsString::default), cx)?;
        }
        "size" => change_attr(
            o,
            key.into(),
            Some(JsString::from(v.to_u32(cx)?.to_string())),
            cx,
        )?,
        "text" => return super::write(o, "text", v, cx),
        _ => change_attr(o, key.into(), Some(v.to_string(cx)?), cx)?,
    }
    Ok(JsValue::undefined())
}

const MAX_ITEMS: usize = 100_000;
fn set_length(o: &JsObject, len: usize, cx: &mut Context) -> JsResult<()> {
    let list = items(o);
    if len > list.len() {
        if len > MAX_ITEMS {
            return Ok(());
        }
        let more = (list.len()..len)
            .map(|_| element("option", owner(o), cx))
            .collect();
        edit::splice(o, more, None, None, false, cx)?;
    } else {
        for node in list.into_iter().skip(len).rev() {
            edit::mutate("remove", &node, &[], cx)?;
        }
    }
    Ok(())
}
pub(super) fn set_item(o: &JsObject, i: usize, v: &JsValue, cx: &mut Context) -> JsResult<()> {
    if v.is_null_or_undefined() {
        if let Some(option) = items(o).get(i) {
            edit::mutate("remove", option, &[], cx)?;
        }
        return Ok(());
    }
    let option = node(v)?;
    if !tag(&option, "OPTION") {
        return Err(invalid("Expected HTMLOptionElement"));
    }
    let list = items(o);
    if let Some(old) = list.get(i) {
        if old != &option {
            edit::splice(
                &parent(old).unwrap(),
                vec![option],
                Some(old.clone()),
                Some(old.clone()),
                false,
                cx,
            )?;
        }
    } else if i < MAX_ITEMS {
        set_length(o, i, cx)?;
        edit::splice(o, vec![option], None, None, false, cx)?;
    }
    Ok(())
}
pub(super) fn reset_form(form: &JsObject, cx: &mut Context) -> JsResult<()> {
    if update(form, |n| std::mem::replace(&mut n.resetting, true)) {
        return Ok(());
    }
    let result = (|| {
        let mut event = Event::new(js_string!("reset"), cx);
        event.bubbles = true;
        event.cancelable = true;
        let object = Event::from_data(event, cx)?;
        if dispatch(form, form, &object, true, cx)? {
            validity::reset(form);
            for s in descendants(&root(form))
                .filter(|v| tag(v, "SELECT") && form_of(v).as_ref() == Some(form))
            {
                for option in items(&s) {
                    let default = has(&option, "selected");
                    update(&option, |n| {
                        n.selection_dirty = false;
                        n.selected = default;
                    });
                }
                reset_default(&s);
            }
        }
        Ok(())
    })();
    update(form, |n| n.resetting = false);
    result
}
fn method(o: &JsObject, key: &str, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    match key {
        "item" => {
            let i = required(args, 0)?.to_u32(cx)? as usize;
            return Ok(nullable(items(o).get(i).cloned()));
        }
        "namedItem" => {
            return Ok(nullable(lists::named_option(
                o,
                &required(args, 0)?.to_string(cx)?,
            )));
        }
        "remove" if args.is_empty() => return edit::mutate("remove", o, args, cx),
        "remove" => {
            let i = args[0].to_i32(cx)? as usize;
            set_item(o, i, &JsValue::null(), cx)?;
        }
        "add" => {
            let entry = node(required(args, 0)?)?;
            if !tag(&entry, "OPTION") && !tag(&entry, "OPTGROUP") {
                return Err(invalid("Expected option or optgroup"));
            }
            let before = args.get_or_undefined(1);
            let mut target = o.clone();
            let anchor = if before.is_null_or_undefined() {
                None
            } else if let Ok(element) = node(before) {
                Some(element)
            } else {
                let index = before.to_i32(cx)? as usize;
                let option = items(o).get(index).cloned();
                if let Some(p) = option.as_ref().and_then(parent) {
                    target = p;
                }
                option
            };
            if anchor.as_ref() != Some(&entry) {
                edit::splice(&target, vec![entry], anchor, None, false, cx)?;
            }
        }
        "reset" => reset_form(o, cx)?,
        _ => unreachable!(),
    }
    Ok(JsValue::undefined())
}

fn construct(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if target.is_undefined() {
        return Err(invalid("Expected new Option()"));
    }
    let doc = cx
        .global_object()
        .get(js_string!("document"), cx)?
        .as_object();
    let option = element("option", doc.clone(), cx);
    if let Some(data) = args.first().filter(|v| !v.is_undefined()) {
        let text = data.to_string(cx)?;
        if !text.is_empty() {
            edit::link(&option, &chars(3, text, doc, cx));
        }
    }
    if let Some(v) = args.get(1).filter(|v| !v.is_undefined()) {
        set_attr(&option, "value".into(), Some(v.to_string(cx)?));
    }
    if args.get_or_undefined(2).to_boolean() {
        set_attr(&option, "selected".into(), Some(JsString::default()));
    }
    update(&option, |n| {
        n.selected = args.get_or_undefined(3).to_boolean()
    });
    Ok(option.into())
}

pub(super) fn receiver(v: &JsValue, which: &str, cx: &mut Context) -> JsResult<JsObject> {
    if which == "OPTIONS" {
        return lists::options_owner(v, cx);
    }
    let o = node(v)?;
    if !tag(&o, which) {
        return Err(invalid("Illegal invocation"));
    }
    Ok(o)
}
fn bind_fields(
    proto: &JsObject,
    which: &'static str,
    fields: &[&'static str],
    methods: &[(&'static str, usize)],
    cx: &mut Context,
) -> JsResult<()> {
    for &key in fields {
        let getter = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |v, _, cx| {
                read(&receiver(v, which, cx)?, key, cx)
            }),
        )
        .name(format!("get {key}"))
        .build();
        let mut desc = PropertyDescriptor::builder()
            .get(getter)
            .enumerable(true)
            .configurable(true);
        if !matches!(
            key,
            "form" | "options" | "selectedOptions" | "type" | "index"
        ) {
            let setter = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure(move |v, args, cx| {
                    write(&receiver(v, which, cx)?, key, args.get_or_undefined(0), cx)
                }),
            )
            .name(format!("set {key}"))
            .length(1)
            .build();
            desc = desc.set(setter);
        }
        proto.define_property_or_throw(JsString::from(key), desc, cx)?;
    }
    for &(key, len) in methods {
        let f = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |v, args, cx| {
                let o = receiver(v, which, cx)?;
                if which == "OPTIONS" && key == "remove" {
                    required(args, 0)?;
                }
                method(&o, key, args, cx)
            }),
        )
        .name(key)
        .length(len)
        .build();
        proto.create_data_property_or_throw(JsString::from(key), f, cx)?;
    }
    Ok(())
}
pub(super) fn install(
    select: &JsObject,
    option: &JsObject,
    group: &JsObject,
    form: &JsObject,
    options: &JsObject,
    cx: &mut Context,
) -> JsResult<()> {
    bind_fields(
        select,
        "SELECT",
        &[
            "form",
            "name",
            "type",
            "options",
            "selectedOptions",
            "selectedIndex",
            "length",
            "size",
            "disabled",
            "multiple",
            "required",
            "value",
        ],
        &[("item", 1), ("namedItem", 1), ("add", 1), ("remove", 0)],
        cx,
    )?;
    bind_fields(
        option,
        "OPTION",
        &[
            "form",
            "index",
            "label",
            "value",
            "text",
            "selected",
            "defaultSelected",
            "disabled",
        ],
        &[],
        cx,
    )?;
    bind_fields(group, "OPTGROUP", &["label", "disabled"], &[], cx)?;
    bind_fields(form, "FORM", &[], &[("reset", 0)], cx)?;
    bind_fields(
        options,
        "OPTIONS",
        &["length", "selectedIndex"],
        &[("add", 1), ("remove", 1)],
        cx,
    )?;
    let iter = boa_engine::JsSymbol::iterator();
    let array = cx.intrinsics().constructors().array().prototype();
    select.define_property_or_throw(
        iter.clone(),
        PropertyDescriptor::builder()
            .value(array.get(iter, cx)?)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    let factory = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(construct))
        .name("Option")
        .constructor(true)
        .build();
    factory.define_property_or_throw(
        js_string!("prototype"),
        PropertyDescriptor::builder()
            .value(option.clone())
            .writable(false)
            .configurable(false),
        cx,
    )?;
    cx.register_global_property(
        js_string!("Option"),
        factory,
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )
}

#[test]
#[ignore = "requires upstream/compare-select.sh"]
fn blink_select() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let cx = &mut realm.cx;
    let form = element("form", None, cx);
    let select = element("select", None, cx);
    edit::link(&form, &select);
    for _ in 0..3 {
        edit::link(&select, &element("option", None, cx));
    }
    let list = items(&select);
    let data = std::fs::read(std::env::var_os("BLINK_SELECT_VECTORS").unwrap()).unwrap();
    let mut bytes = data.into_iter();
    for mask in 0..256usize {
        let boolean = |bit| (mask & bit != 0).then(JsString::default);
        set_attr(&select, "multiple".into(), boolean(64));
        set_attr(
            &select,
            "size".into(),
            Some(JsString::from(if mask & 128 != 0 { "3" } else { "1" })),
        );
        for (i, o) in list.iter().enumerate() {
            set_attr(o, "selected".into(), boolean(1 << i));
            set_attr(o, "disabled".into(), boolean(8 << i));
        }
        for index in -1i32..=3 {
            for action in 0..8usize {
                let mut check = || {
                    let state = list.iter().fold(0u8, |x, o| {
                        get(o, |n| {
                            x * 4 + 2 * u8::from(n.selection_dirty) + u8::from(n.selected)
                        })
                    });
                    let got = (state << 2) | (selected_index(&list) + 1) as u8;
                    assert_eq!(
                        got,
                        bytes.next().unwrap(),
                        "mask {mask} index {index} action {action}"
                    );
                };
                reset_form(&form, cx).unwrap();
                check();
                write(&select, "selectedIndex", &JsValue::from(index), cx).unwrap();
                check();
                for (i, o) in list.iter().enumerate() {
                    set_selected(o, action & (1 << i) != 0, true);
                    check();
                }
                reset_form(&form, cx).unwrap();
                check();
            }
        }
    }
    assert!(bytes.next().is_none());
}
