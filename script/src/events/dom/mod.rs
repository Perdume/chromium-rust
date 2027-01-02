// Blink core/dom/{node,container_node,document_fragment,character_data}.cc.
// See upstream/NOTICES. JS wrappers and dispatch share a single parent edge.
mod attributes;
mod bridge;
pub(super) mod canvas;
mod tokens;
use std::collections::BTreeMap;
pub(crate) mod cssom;
mod custom;
mod edit;
pub(crate) mod fonts;
mod geometry;
mod indexed;
mod inline;
mod lists;
mod mutations;
mod parser;
pub(crate) mod pictures;
mod range;
mod scripts;
mod select;
pub(super) mod shadow;
mod sheets;
pub(super) mod slots;
mod validity;
pub(super) use validity::checkable::before_click;
pub(crate) use validity::submission::{activates_form, disabled_click};
pub(crate) use validity::submission::{edit_value, form_data, implicit_submit};

pub(crate) fn html_element(v: &JsValue) -> JsResult<JsObject> {
    let o = node(v)?;
    if !get(&o, |n| n.kind == 1 && n.html()) {
        return Err(invalid("Expected HTMLElement"));
    }
    Ok(o)
}
use super::*;
use boa_engine::object::ConstructorBuilder;
pub(crate) use bridge::listens_in_shadow;
pub use bridge::{connect, elements, resume, snapshot};
use mutations::Change;
pub use scripts::{execute, external};

#[derive(Trace, Finalize)]
pub(in crate::events) struct Node {
    kind: u8,
    name: JsString,
    namespace: Option<JsString>,
    qualified: Option<JsString>,
    xml: bool,
    mime: Option<JsString>,
    custom: Option<boa_gc::Gc<custom::Definition>>,
    custom_failed: bool,
    is_value: Option<JsString>,
    inline_style: Option<JsObject>,
    typed_style: Option<JsObject>,
    computed_map: Option<JsObject>,
    text: JsString,
    attrs: Vec<attributes::Entry>,
    children: Vec<JsObject>,
    lists: [Option<JsObject>; 5],
    control: Option<Box<validity::Control>>,
    selected: bool,
    selection_dirty: bool,
    resetting: bool,
    classes: Option<JsObject>,
    quirks: bool,
    started: bool,
    image: Option<Box<pictures::Image>>,
    canvas_context: Option<JsObject>,
    placeholder: bool,
    toggle: Option<(bool, crate::timers::Key)>,
    current_script: Option<JsObject>,
    focused: Option<JsObject>,
    scripts: Option<JsObject>,
    attr_map: Option<JsObject>,
    attr_owner: Option<JsObject>,
    content: Option<JsObject>,
    manual_slot: Option<JsObject>,
    manual_nodes: Vec<JsObject>,
    sheet: Option<JsObject>,
    adopted: Option<(JsObject, JsObject)>,
    attached: Option<JsObject>,
    shadow: Option<Box<shadow::Root>>,
    registrations: Vec<boa_gc::Gc<mutations::Registration>>,
    owner: Option<JsObject>,
}

impl Node {
    fn qualified_name(&self) -> JsString {
        self.qualified
            .clone()
            .unwrap_or_else(|| JsString::from(self.name.to_std_string_lossy().to_ascii_lowercase()))
    }
    fn local_name(&self) -> JsString {
        let name = self.qualified_name();
        if self.qualified.is_some()
            && let Some(i) = name.iter().position(|c| c == 58)
        {
            return name.slice(i + 1, name.len());
        }
        name
    }

    fn html(&self) -> bool {
        self.namespace
            .as_ref()
            .is_some_and(|ns| ns == "http://www.w3.org/1999/xhtml")
    }
}

pub(super) struct Prototypes {
    node: JsObject,
    attribute: JsObject,
    node_list: JsObject,
    html_collection: JsObject,
    pub(super) element: JsObject,
    body: JsObject,
    select: JsObject,
    option: JsObject,
    optgroup: JsObject,
    form: JsObject,
    controls: BTreeMap<&'static str, JsObject>,
    options: JsObject,
    anchor: JsObject,
    area: JsObject,
    script: JsObject,
    image: JsObject,
    canvas: JsObject,
    offscreen: JsObject,
    details: JsObject,
    fragment: JsObject,
    css_sheet: JsObject,
    sheet_list: JsObject,
    style_element: JsObject,
    slot: JsObject,
    shadow: JsObject,
    html_element: JsObject,
    text: JsObject,
    comment: JsObject,
    doc: JsObject,
}

fn get<R>(o: &JsObject, f: impl FnOnce(&Node) -> R) -> R {
    let t = o.downcast_ref::<Target>().unwrap();
    f(t.dom.as_ref().unwrap())
}
fn update<R>(o: &JsObject, f: impl FnOnce(&mut Node) -> R) -> R {
    let mut t = o.downcast_mut::<Target>().unwrap();
    f(t.dom.as_mut().unwrap())
}
pub(super) fn node(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.downcast_ref::<Target>().is_some_and(|t| t.dom.is_some()))
        .ok_or_else(|| invalid("Expected Node"))
}
pub(super) fn kind(o: &JsObject) -> u8 {
    get(o, |n| n.kind)
}
fn parent(o: &JsObject) -> Option<JsObject> {
    if kind(o) == 9 {
        None
    } else {
        // The event chain can terminate at Window. Only DOM nodes can
        // provide tree ancestry, including a host for slot assignment.
        o.downcast_ref::<Target>()
            .unwrap()
            .parent
            .clone()
            .filter(|p| {
                p.downcast_ref::<Target>()
                    .is_some_and(|target| target.dom.is_some())
            })
    }
}
fn children(o: &JsObject) -> Vec<JsObject> {
    get(o, |n| n.children.clone())
}
fn owner(o: &JsObject) -> Option<JsObject> {
    if kind(o) == 9 {
        Some(o.clone())
    } else {
        get(o, |n| n.owner.clone())
    }
}
fn root(o: &JsObject) -> JsObject {
    let mut r = o.clone();
    while let Some(p) = parent(&r) {
        r = p
    }
    r
}
fn contains(o: &JsObject, other: &JsObject) -> bool {
    let mut p = Some(other.clone());
    while let Some(cur) = p {
        if cur == *o {
            return true;
        }
        p = parent(&cur);
    }
    false
}
fn descendants(o: &JsObject) -> impl Iterator<Item = JsObject> {
    let mut stack = children(o);
    stack.reverse();
    std::iter::from_fn(move || {
        let cur = stack.pop()?;
        get(&cur, |n| stack.extend(n.children.iter().rev().cloned()));
        Some(cur)
    })
}
use attributes::{attr, change_attr, set_attr};
fn target(
    kind: u8,
    name: &str,
    text: JsString,
    owner: Option<JsObject>,
    parent: Option<JsObject>,
) -> Target {
    Target {
        offscreen: None,
        dom: Some(Node {
            kind,
            name: JsString::from(name),
            qualified: None,
            xml: false,
            mime: None,
            custom: None,
            custom_failed: false,
            is_value: None,
            inline_style: None,
            typed_style: None,
            computed_map: None,
            namespace: (kind == 1).then_some(js_string!("http://www.w3.org/1999/xhtml")),
            text,
            attrs: vec![],
            children: vec![],
            lists: Default::default(),
            control: None,
            selected: false,
            selection_dirty: false,
            resetting: false,
            registrations: vec![],
            content: None,
            manual_slot: None,
            manual_nodes: vec![],
            sheet: None,
            adopted: None,
            attached: None,
            shadow: None,
            classes: None,
            quirks: false,
            started: false,
            image: (kind == 1 && name == "IMG").then(Box::default),
            canvas_context: None,
            placeholder: false,
            toggle: None,
            current_script: None,
            focused: None,
            scripts: None,
            attr_map: None,
            attr_owner: None,
            owner,
        }),
        parent,
        serial: 0,
        listeners: vec![],
        clicking: false,
        effect: None,
        effects: vec![],
        retired: None,
    }
}
fn make(
    kind: u8,
    name: &str,
    text: JsString,
    owner: Option<JsObject>,
    cx: &mut Context,
) -> JsObject {
    let p = &cx.get_data::<State>().unwrap().prototypes;
    let proto = match kind {
        1 if name == "STYLE" => &p.style_element,
        1 if name == "SLOT" => &p.slot,
        1 if name == "SELECT" => &p.select,
        1 if name == "OPTION" => &p.option,
        1 if name == "OPTGROUP" => &p.optgroup,
        1 if name == "FORM" => &p.form,
        1 if name == "BODY" => &p.body,
        1 if name == "A" => &p.anchor,
        1 if name == "AREA" => &p.area,
        1 if name == "IMG" => &p.image,
        1 if name == "CANVAS" => &p.canvas,
        1 if name == "DETAILS" => &p.details,
        1 if name == "SCRIPT" => &p.script,
        1 => p.controls.get(name).unwrap_or(&p.html_element),
        2 => &p.attribute,
        3 => &p.text,
        8 => &p.comment,
        11 => &p.fragment,
        _ => &p.node,
    }
    .clone();
    let mut builder = ObjectInitializer::with_native_data_and_proto(
        target(kind, name, text, owner, None),
        proto,
        cx,
    );
    let o = builder.build();
    if kind == 1 && name == "SELECT" {
        lists::select_indices(&o, cx);
    }
    o
}
fn chars(kind: u8, text: JsString, owner: Option<JsObject>, cx: &mut Context) -> JsObject {
    make(
        kind,
        match kind {
            3 => "#text",
            8 => "#comment",
            _ => "#document-fragment",
        },
        text,
        owner,
        cx,
    )
}
pub(super) fn element(tag: &str, owner: Option<JsObject>, cx: &mut Context) -> JsObject {
    make(1, &tag.to_ascii_uppercase(), JsString::default(), owner, cx)
}
// Keep the case-sensitive qualified name apart from the HTML tagName.
fn element_ns(ns: &str, tag: &str, owner: Option<JsObject>, cx: &mut Context) -> JsObject {
    let html = ns == "http://www.w3.org/1999/xhtml";
    let xml = owner.as_ref().is_some_and(|doc| get(doc, |n| n.xml));
    let obj = if html && !xml {
        element(tag, owner, cx)
    } else {
        make(1, tag, JsString::default(), owner, cx)
    };
    if html && (xml || tag.contains(':')) {
        let p = &cx.get_data::<State>().unwrap().prototypes;
        match tag.rsplit(':').next().unwrap() {
            "select" => lists::select_indices(&obj, cx),
            "option" => {
                obj.set_prototype(Some(p.option.clone()));
            }
            "optgroup" => {
                obj.set_prototype(Some(p.optgroup.clone()));
            }
            "form" => {
                obj.set_prototype(Some(p.form.clone()));
            }
            local => {
                if let Some(proto) = p.controls.get(local.to_ascii_uppercase().as_str()) {
                    obj.set_prototype(Some(proto.clone()));
                }
            }
        }
    }
    if !html {
        obj.set_prototype(Some(
            cx.get_data::<State>().unwrap().prototypes.element.clone(),
        ));
    }
    update(&obj, |n| {
        n.qualified = Some(JsString::from(tag));
        n.namespace = (!ns.is_empty()).then(|| JsString::from(ns));
        if !html {
            n.image = (ns == "http://www.w3.org/2000/svg"
                && tag.rsplit(':').next() == Some("image"))
            .then(Box::default);
        }
    });
    obj
}
fn shallow(o: &JsObject, cx: &mut Context) -> JsObject {
    let (name, text, attrs) = get(o, |n| {
        (
            n.name.to_std_string_lossy(),
            n.text.clone(),
            n.attrs.clone(),
        )
    });
    let new = if kind(o) == 1 && get(o, |n| n.qualified.is_some()) {
        let (ns, q) = get(o, |n| {
            (n.namespace.clone().unwrap_or_default(), n.qualified_name())
        });
        element_ns(
            &ns.to_std_string_lossy(),
            &q.to_std_string_lossy(),
            owner(o),
            cx,
        )
    } else {
        make(kind(o), &name, text, owner(o), cx)
    };
    if get(o, |n| n.kind == 1 && !n.html()) {
        new.set_prototype(Some(
            cx.get_data::<State>().unwrap().prototypes.element.clone(),
        ));
    }

    update(&new, |n| {
        n.is_value = get(o, |old| old.is_value.clone());
        n.started = get(o, |old| old.started);
        n.namespace = get(o, |old| old.namespace.clone());
        n.qualified = get(o, |old| old.qualified.clone());
        n.image = get(o, |old| old.image.is_some()).then(Box::default);
        n.selected = get(o, |old| old.selected);
        n.selection_dirty = get(o, |old| old.selection_dirty);
        n.control = validity::clone_values(o);
        n.attrs = attrs;
        for entry in &mut n.attrs {
            entry.node = None;
        }
    });
    new
}
#[allow(clippy::mutable_key_type)] // GC object identity remains stable.
fn copy_node(o: &JsObject, deep: bool, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) == 9 || shadow::host(o).is_some() {
        return Err(event::exception("NotSupportedError", cx)?);
    }
    let result = shallow(o, cx);
    {
        let mut templates = std::collections::HashSet::new();
        let mut stack = vec![(o.clone(), result.clone(), deep)];
        while let Some((from, to, with_children)) = stack.pop() {
            if let Some((source, copy)) = shadow::copy(&from, &to, cx) {
                stack.push((source, copy, true));
            }
            if !with_children {
                continue;
            }

            if let Some(content) = get(&from, |n| n.content.clone()) {
                if !templates.insert(content.clone()) {
                    return Err(event::exception("HierarchyRequestError", cx)?);
                }
                stack.push((content, parser::contents(&to, cx), true));
            }
            for child in children(&from) {
                let new = shallow(&child, cx);
                edit::link(&to, &new);
                stack.push((child, new, true));
            }
        }
    }
    custom::upgrade_tree(&result, cx);
    Ok(result.into())
}

pub fn document(cx: &mut Context) -> ObjectInitializer<'_> {
    let data = target(
        9,
        "#document",
        JsString::default(),
        None,
        Some(cx.global_object()),
    );
    let proto = cx.get_data::<State>().unwrap().prototypes.doc.clone();
    let mut builder = ObjectInitializer::with_native_data_and_proto(data, proto, cx);
    builder.function(
        NativeFunction::from_fn_ptr(event::create),
        js_string!("createEvent"),
        1,
    );
    builder
}
fn secondary_document(title: Option<JsString>, cx: &mut Context) -> JsResult<JsObject> {
    let doc = document(cx).build();
    doc.downcast_mut::<Target>().unwrap().parent = None;
    let create = |tag: &str, cx: &mut Context| element(tag, Some(doc.clone()), cx);
    let html = create("html", cx);
    let head = create("head", cx);
    edit::link(
        &doc,
        &make(10, "html", JsString::default(), Some(doc.clone()), cx),
    );
    edit::link(&doc, &html);
    edit::link(&html, &head);
    edit::link(&html, &create("body", cx));
    if let Some(title) = title {
        let t = create("title", cx);
        edit::link(&head, &t);
        edit::link(&t, &chars(3, title.clone(), Some(doc.clone()), cx));
        doc.create_data_property_or_throw(js_string!("title"), title, cx)?;
    }
    Ok(doc)
}
fn sibling(o: &JsObject, forward: bool, elements: bool) -> Option<JsObject> {
    let mut list = children(&parent(o)?);
    if !forward {
        list.reverse()
    }
    let mut iter = list.into_iter();
    iter.find(|v| v == o)?;
    iter.find(|v| !elements || kind(v) == 1)
}
fn read(o: &JsObject, key: &str, cx: &mut Context) -> JsResult<JsValue> {
    let elem = |v: &JsObject| kind(v) == 1;
    let k = kind(o);
    let data = matches!(k, 2 | 3 | 4 | 7 | 8);
    Ok(match key {
        "offsetWidth" | "offsetHeight" | "offsetTop" | "offsetLeft" | "offsetParent"
        | "clientLeft" | "clientTop" | "clientHeight" | "clientWidth" | "scrollWidth"
        | "scrollHeight" => return geometry::read(o, key, cx),
        "contentType" => get(o, |n| {
            n.mime.clone().unwrap_or({
                if n.xml {
                    js_string!("application/xml")
                } else {
                    js_string!("text/html")
                }
            })
        })
        .into(),
        "attributeStyleMap" => cssom::typed::element_map(o, false, cx)?,
        "style" if cssom::active(cx) => cssom::inline(o, cx)?,
        "style" => inline::style(o, cx)?,
        "defaultView" => {
            if cx
                .global_object()
                .get(js_string!("document"), cx)?
                .as_object()
                .as_ref()
                == Some(o)
            {
                cx.global_object().into()
            } else {
                JsValue::null()
            }
        }
        "ownerElement" => nullable(get(o, |n| n.attr_owner.clone())),
        "specified" => true.into(),
        "adoptedStyleSheets" => return sheets::adoption::get_list(o, cx),
        "styleSheets" => return sheets::list(o, cx),
        "sheet" => sheets::sheet(o, cx),
        "assignedSlot" => nullable(slots::assigned_slot(o, true)),
        "slot" => attr(o, "slot").unwrap_or_default().into(),
        "name" if select::tag(o, "SLOT") => attr(o, "name").unwrap_or_default().into(),
        "name" => get(o, |n| n.name.clone()).into(),
        "value" => get(o, |n| n.text.clone()).into(),
        "localName" if k == 2 && get(o, |n| n.namespace.is_none()) => {
            get(o, |n| n.name.clone()).into()
        }
        "baseURI" => JsString::from(owner(o).map_or_else(
            || crate::modules::document_url(cx),
            |doc| scripts::base_uri(&doc, cx),
        ))
        .into(),
        "documentURI" | "URL" => JsString::from(crate::modules::document_url(cx)).into(),
        "nodeName" | "tagName" | "target" => get(o, |n| n.name.clone()).into(),
        "namespaceURI" => get(o, |n| n.namespace.clone())
            .map(Into::into)
            .unwrap_or_else(JsValue::null),
        "localName" => get(o, Node::local_name).into(),
        "prefix" => get(o, |n| {
            n.qualified
                .as_ref()
                .and_then(|name| name.iter().position(|c| c == 58).map(|i| name.slice(0, i)))
        })
        .map(Into::into)
        .unwrap_or_else(JsValue::null),
        "length" => get(o, |n| n.text.len()).into(),
        "nodeType" => i32::from(k).into(),
        "isConnected" => shadow::connected(o).into(),
        "host" | "shadowRoot" | "mode" | "delegatesFocus" | "slotAssignment" | "clonable"
        | "serializable" => return shadow::read(o, key),
        "ownerDocument" => nullable(get(o, |n| n.owner.clone())),
        "currentScript" => nullable(get(o, |n| n.current_script.clone())),
        "scripts" => {
            if let Some(list) = get(o, |n| n.scripts.clone()) {
                return Ok(list.into());
            }
            let list = lists::tags(o, "script".into(), cx)?;
            update(o, |n| n.scripts = list.as_object());
            list
        }
        "text" => scripts::text(o).into(),
        "crossOrigin" => match attr(o, "crossorigin") {
            None => JsValue::null(),
            Some(v)
                if v.to_std_string_lossy()
                    .eq_ignore_ascii_case("use-credentials") =>
            {
                js_string!("use-credentials").into()
            }
            Some(_) => js_string!("anonymous").into(),
        },
        "referrerPolicy" => {
            let v = attr(o, "referrerpolicy")
                .unwrap_or_default()
                .to_std_string_lossy()
                .to_ascii_lowercase();
            if matches!(
                v.as_str(),
                "no-referrer"
                    | "no-referrer-when-downgrade"
                    | "origin"
                    | "origin-when-cross-origin"
                    | "same-origin"
                    | "strict-origin"
                    | "strict-origin-when-cross-origin"
                    | "unsafe-url"
            ) {
                JsString::from(v).into()
            } else {
                JsString::default().into()
            }
        }
        "width" | "height" if pictures::is_image(o) => return pictures::property(o, key),
        "complete" | "currentSrc" | "naturalWidth" | "naturalHeight" => {
            return pictures::property(o, key);
        }
        "media" | "alt" => attr(o, key).unwrap_or_default().into(),
        "width" | "height" => canvas::dimension(o, key).into(),
        "open" => attr(o, "open").is_some().into(),
        "noModule" => attr(o, "nomodule").is_some().into(),
        "defer" => attr(o, "defer").is_some().into(),
        "href" | "src" => {
            let Some(src) = attr(o, key) else {
                return Ok(js_string!().into());
            };
            owner(o)
                .and_then(|doc| url::Url::parse(&scripts::base_uri(&doc, cx)).ok())
                .and_then(|base| base.join(&src.to_std_string_lossy()).ok())
                .map(|url| JsString::from(url.as_str()))
                .unwrap_or(src)
                .into()
        }
        "language" | "charset" | "integrity" => attr(o, key).unwrap_or_default().into(),
        "compatMode" => JsString::from(if get(o, |n| n.quirks) {
            "BackCompat"
        } else {
            "CSS1Compat"
        })
        .into(),
        "doctype" => nullable(children(o).into_iter().find(|c| kind(c) == 10)),
        "documentElement" | "firstElementChild" => nullable(children(o).into_iter().find(elem)),
        "activeElement" => {
            if let Some(active) = shadow::active(o) {
                active.into()
            } else if kind(o) == 11 {
                JsValue::null()
            } else {
                read(o, "body", cx)?
            }
        }
        "body" | "head" => nullable(
            descendants(o).find(|v| get(v, |n| n.name == key.to_ascii_uppercase().as_str())),
        ),
        "parentNode" => nullable(parent(o)),
        "parentElement" => nullable(parent(o).filter(elem)),
        "firstChild" => nullable(get(o, |n| n.children.first().cloned())),
        "lastChild" => nullable(get(o, |n| n.children.last().cloned())),
        "lastElementChild" => nullable(children(o).into_iter().rfind(elem)),
        "nextSibling" | "previousSibling" | "nextElementSibling" | "previousElementSibling" => {
            nullable(sibling(o, key.starts_with("next"), key.contains("Element")))
        }
        "childElementCount" => get(o, |n| n.children.iter().filter(|v| elem(v)).count()).into(),
        "childNodes" => lists::live(o, false, cx)?,
        "children" => lists::live(o, true, cx)?,
        "content" if get(o, |n| n.name == "TEMPLATE") => parser::contents(o, cx).into(),
        "innerHTML" => JsString::from(edit::markup(&parser::contents(o, cx), false)).into(),
        "outerHTML" => JsString::from(edit::markup(o, true)).into(),
        "data" | "nodeValue" | "textContent" | "innerText" if data => {
            get(o, |n| n.text.clone()).into()
        }
        "nodeValue" | "data" => JsValue::null(),
        "textContent" | "innerText" if matches!(k, 9 | 10) => JsValue::null(),
        "textContent" | "innerText" => {
            let mut units = Vec::new();
            for t in descendants(o).filter(|v| matches!(kind(v), 3 | 4)) {
                get(&t, |n| units.extend(n.text.iter()))
            }
            JsString::from(units.as_slice()).into()
        }
        "classList" => tokens::classes(o, cx)?,
        "attributes" => attributes::map(o, cx)?,
        "type" => attr(o, "type").unwrap_or_default().into(),
        "id" | "title" | "className" => attr(o, if key == "className" { "class" } else { key })
            .unwrap_or_default()
            .into(),
        _ => JsValue::undefined(),
    })
}
// HTMLDetailsElement::ParseAttribute coalesces consecutive changes.
fn queue_toggle(o: &JsObject, old: bool, cx: &mut Context) {
    let old = if let Some((first, key)) = get(o, |n| n.toggle) {
        crate::timers::cancel_dom_task(cx, key);
        first
    } else {
        old
    };
    let node = o.clone();
    let key = crate::timers::queue_dom_task(cx, move |cx| {
        update(&node, |n| n.toggle = None);
        let event = payload::toggle(old, attr(&node, "open").is_some(), cx)?;
        dispatch(&node, &node, &event, true, cx)?;
        Ok(JsValue::undefined())
    });
    update(o, |n| n.toggle = Some((old, key)));
}
fn change_text(o: &JsObject, text: JsString, cx: &mut Context) -> JsResult<()> {
    range::text_edit(o, 0, get(o, |n| n.text.len()), text.len(), cx);
    assign_text(o, text, cx)
}
fn replace_text(
    o: &JsObject,
    start: usize,
    end: usize,
    text: JsString,
    cx: &mut Context,
) -> JsResult<()> {
    let mut data = get(o, |n| n.text.iter().collect::<Vec<_>>());
    if start > end || end > data.len() {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    range::text_edit(o, start, end - start, text.len(), cx);
    data.splice(start..end, text.iter());
    assign_text(o, JsString::from(data.as_slice()), cx)
}
fn assign_text(o: &JsObject, text: JsString, cx: &mut Context) -> JsResult<()> {
    let old = Some(get(o, |n| n.text.clone()));
    Change {
        old,
        ..Change::default()
    }
    .enqueue(o, cx)?;
    update(o, |n| n.text = text);
    Ok(())
}
fn character_data(
    name: &str,
    o: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    if !matches!(kind(o), 3 | 4 | 7 | 8) {
        return Err(invalid("Expected CharacterData"));
    }
    let offset = if name == "appendData" {
        None
    } else {
        Some(required(args, 0)?.to_u32(cx)? as usize)
    };
    let count = if matches!(name, "replaceData" | "deleteData" | "substringData") {
        required(args, 1)?.to_u32(cx)? as usize
    } else {
        0
    };
    let text = match name {
        "appendData" => required(args, 0)?.to_string(cx)?,
        "insertData" => required(args, 1)?.to_string(cx)?,
        "replaceData" => required(args, 2)?.to_string(cx)?,
        _ => JsString::default(),
    };
    let data = get(o, |n| n.text.iter().collect::<Vec<_>>());
    let start = offset.unwrap_or(data.len());
    if start > data.len() {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    let end = start.saturating_add(count).min(data.len());
    if name == "substringData" {
        return Ok(JsString::from(&data[start..end]).into());
    }
    replace_text(o, start, end, text, cx)?;
    Ok(JsValue::undefined())
}
fn write(o: &JsObject, key: &str, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if matches!(key, "width" | "height") {
        let value = v.to_u32(cx)?;
        if get(o, |n| n.placeholder) {
            return Err(event::exception("InvalidStateError", cx)?);
        }
        change_attr(o, key.into(), Some(JsString::from(value.to_string())), cx)?;
        return Ok(JsValue::undefined());
    }
    if key == "crossOrigin" || key == "referrerPolicy" {
        let value = if v.is_null_or_undefined() {
            None
        } else {
            Some(v.to_string(cx)?)
        };
        change_attr(o, key.to_ascii_lowercase(), value, cx)?;
        return Ok(JsValue::undefined());
    }
    if matches!(key, "noModule" | "defer" | "open") {
        change_attr(
            o,
            key.to_ascii_lowercase(),
            v.to_boolean().then(JsString::default),
            cx,
        )?;
        return Ok(JsValue::undefined());
    }
    if key == "adoptedStyleSheets" {
        return sheets::adoption::assign(o, v, cx);
    }
    if matches!(key, "innerHTML" | "outerHTML") {
        let text = if v.is_null() {
            JsString::default()
        } else {
            v.to_string(cx)?
        };
        parser::replace(o, key == "outerHTML", &text, cx)?;
        return Ok(JsValue::undefined());
    }
    let text = if v.is_null_or_undefined() && matches!(key, "nodeValue" | "textContent") {
        JsString::default()
    } else {
        v.to_string(cx)?
    };
    match key {
        "style" if kind(o) == 1 && cssom::active(cx) => cssom::set_text(o, &text, cx)?,
        "style" if kind(o) == 1 => change_attr(o, "style".into(), Some(text), cx)?,
        "value" | "nodeValue" | "textContent" if kind(o) == 2 => {
            attributes::set_value(o, text, cx)?
        }
        "slot" | "name" | "type" | "alt" | "media" | "src" | "href" | "charset" | "language"
        | "integrity" => change_attr(o, key.into(), Some(text), cx)?,
        "id" | "title" | "className" | "classList" => change_attr(
            o,
            if matches!(key, "id" | "title") {
                key
            } else {
                "class"
            }
            .into(),
            Some(text),
            cx,
        )?,
        _ if matches!(kind(o), 3 | 4 | 7 | 8) => change_text(o, text, cx)?,
        "text" | "textContent" | "innerText" if matches!(kind(o), 1 | 11) => {
            let nodes = if text.is_empty() {
                vec![]
            } else {
                vec![chars(3, text, owner(o), cx)]
            };
            edit::replace_all(o, nodes, cx)?;
        }
        _ => (),
    }
    Ok(JsValue::undefined())
}
fn method(name: &str, o: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let first = args.get_or_undefined(0);
    match name {
        "insertAdjacentHTML" | "insertAdjacentText" | "insertAdjacentElement" => {
            parser::adjacent(o, name, args, cx)
        }
        "computedStyleMap" => cssom::typed::element_map(o, true, cx),
        "animate" if kind(o) == 1 => crate::events::animations::create::animate(o, args, cx),
        "getAnimations" | "getBoundingClientRect" | "getClientRects" => geometry::read(o, name, cx),
        "focus" | "blur" => validity::focus(o, name == "focus", cx),
        "decode" => pictures::decode(o, cx),
        "getContext" => canvas::context(o, args, cx),
        "toDataURL" | "toBlob" => canvas::encode::html(o, args, name == "toBlob", cx),
        "transferControlToOffscreen" => canvas::offscreen::transfer_control(o, cx),
        "appendData" | "deleteData" | "insertData" | "replaceData" | "substringData" => {
            character_data(name, o, args, cx)
        }
        "contains" => {
            Ok((!required(args, 0)?.is_null_or_undefined() && contains(o, &node(first)?)).into())
        }
        "assign" | "assignedNodes" | "assignedElements" => slots::method(o, name, args, cx),
        "setHTMLUnsafe" => {
            if kind(o) != 1 && shadow::host(o).is_none() {
                return Err(invalid("Expected Element or ShadowRoot"));
            }
            let text = required(args, 0)?.to_string(cx)?;
            parser::replace(o, false, &text, cx)?;
            let templates = descendants(&parser::contents(o, cx))
                .filter(|v| select::tag(v, "TEMPLATE"))
                .collect::<Vec<_>>();
            shadow::declarative(&templates, cx)?;
            Ok(JsValue::undefined())
        }
        "moveBefore" => edit::move_before(o, args, cx),
        "getRootNode" => shadow::root_node(o, first, cx),
        "attachShadow" => shadow::attach(o, required(args, 0)?, cx),
        "adoptNode" | "importNode" => shadow::transfer(o, args, name == "importNode", cx),
        "hasChildNodes" => Ok(get(o, |n| !n.children.is_empty()).into()),
        "createRange" => range::create(o, cx),
        "splitText" => Ok(range::split(o, required(args, 0)?.to_u32(cx)? as usize, cx)?.into()),
        "normalize" => {
            edit::normalize(o, cx)?;
            Ok(JsValue::undefined())
        }
        "cloneNode" => copy_node(o, first.to_boolean(), cx),
        "createElementNS" => {
            let ns = required(args, 0)?;
            let ns = if ns.is_null() || ns.is_undefined() {
                String::new()
            } else {
                ns.to_string(cx)?.to_std_string_lossy()
            };
            let tag = required(args, 1)?.to_string(cx)?.to_std_string_lossy();
            if tag.is_empty() || tag.contains([' ', '\n', '\t', '\r', '\x0c', '/', '>', '\0']) {
                return Err(event::exception("InvalidCharacterError", cx)?);
            }
            let (prefix, local) = tag.split_once(':').unwrap_or(("", &tag));
            if (tag.contains(':')
                && (prefix.is_empty() || ns.is_empty() || local.is_empty() || local.contains(':')))
                || (prefix == "xml" && ns != "http://www.w3.org/XML/1998/namespace")
                || ((prefix == "xmlns" || tag == "xmlns")
                    != (ns == "http://www.w3.org/2000/xmlns/"))
            {
                return Err(event::exception("NamespaceError", cx)?);
            }
            custom::create(element_ns(&ns, &tag, owner(o), cx), args.get(2), cx)
        }
        "createElement" => {
            let tag = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
            if tag.is_empty() || tag.contains([' ', '\n', '\t', '\r', '\x0c', '/', '>', '\0']) {
                let detail = format!(
                    "Failed to execute 'createElement' on 'Document': The tag name provided ('{tag}') is not a valid name."
                );
                return Err(exception::with_message(
                    "InvalidCharacterError",
                    Some(&detail),
                    cx,
                )?);
            }
            if get(o, |n| n.xml) {
                return Ok(element_ns("", &tag, owner(o), cx).into());
            }
            custom::create(element(&tag, owner(o), cx), args.get(1), cx)
        }
        "createTextNode" | "createComment" => Ok(chars(
            if name == "createTextNode" { 3 } else { 8 },
            required(args, 0)?.to_string(cx)?,
            owner(o),
            cx,
        )
        .into()),
        "createCDATASection" => Ok(make(
            4,
            "#cdata-section",
            required(args, 0)?.to_string(cx)?,
            owner(o),
            cx,
        )
        .into()),
        "createDocumentFragment" => Ok(chars(11, JsString::default(), owner(o), cx).into()),
        "createProcessingInstruction" => {
            let key = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
            let data = required(args, 1)?.to_string(cx)?;
            Ok(make(7, &key, data, owner(o), cx).into())
        }
        "createAttribute"
        | "createAttributeNS"
        | "getAttributeNames"
        | "toggleAttribute"
        | "hasAttributes"
        | "getAttributeNode"
        | "getAttributeNodeNS"
        | "setAttributeNode"
        | "setAttributeNodeNS"
        | "removeAttributeNode"
        | "getAttributeNS"
        | "hasAttributeNS"
        | "setAttributeNS"
        | "removeAttributeNS"
        | "setAttribute"
        | "removeAttribute"
        | "getAttribute"
        | "hasAttribute" => attributes::call(name, o, args, cx),
        "getElementsByTagNameNS" => lists::by_namespace(o, args, cx),
        "getElementsByClassName" => lists::by_class(o, required(args, 0)?.to_string(cx)?, cx),
        "matches"
        | "querySelector"
        | "getElementById"
        | "querySelectorAll"
        | "getElementsByTagName" => {
            let query = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
            if name == "getElementsByTagName" {
                return lists::tags(o, query, cx);
            }
            let list = if name == "getElementById" {
                Vec::new()
            } else if let Some(list) = selectors(&query) {
                list
            } else {
                return Err(event::exception("SyntaxError", cx)?);
            };
            if name == "matches" {
                return Ok(list.iter().any(|q| matches_selector(o, q)).into());
            }
            let mut results = descendants(o).filter(|item| {
                if kind(item) != 1 {
                    return false;
                }
                if name == "getElementById" {
                    return !query.is_empty()
                        && attr(item, "id").is_some_and(|s| s == query.as_str());
                }
                list.iter().any(|q| matches_selector(item, q))
            });
            if matches!(name, "querySelector" | "getElementById") {
                Ok(nullable(results.next()))
            } else {
                lists::snapshot(results.collect(), cx)
            }
        }
        _ => edit::mutate(name, o, args, cx),
    }
}
// Preserve separators inside attribute strings and functional pseudos.
// Each pair contains a compound and the combinator to its left.
type Selector<'a> = Vec<(char, &'a str)>;
fn selectors(query: &str) -> Option<Vec<Selector<'_>>> {
    use cssparser::{Parser, Token};
    let mut parser = Parser::new(query);
    let mut list = Vec::new();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut pending = ' ';
    while let Ok(token) = parser.next_including_whitespace() {
        let (sep, len) = match token {
            Token::WhiteSpace(s) => (' ', s.len()),
            Token::Comma => (',', 1),
            Token::Delim(c @ ('+' | '~' | '>')) => (*c, 1),
            Token::Colon => {
                let mut name = parser.next_including_whitespace();
                if matches!(name, Ok(Token::Colon)) {
                    name = parser.next_including_whitespace();
                }
                if !matches!(name, Ok(Token::Ident(_) | Token::Function(_))) {
                    return None;
                }
                continue;
            }
            Token::Delim('.') => {
                if !matches!(parser.next_including_whitespace(), Ok(Token::Ident(_))) {
                    return None;
                }
                continue;
            }
            token if token.is_parse_error() => return None,
            _ => continue,
        };
        let end = parser.position().byte_index();
        let part = &query[start..end - len];
        if !part.is_empty() {
            parts.push((pending, part));
            pending = ' ';
        }
        start = end;
        if sep != ' ' {
            if parts.is_empty() || pending != ' ' {
                return None;
            }
            if sep == ',' {
                list.push(std::mem::take(&mut parts));
            } else {
                pending = sep;
            }
        }
    }
    if start < query.len() {
        parts.push((pending, &query[start..]));
    } else if pending != ' ' {
        return None;
    }
    if parts.is_empty() {
        return None;
    }
    list.push(parts);
    Some(list)
}
fn matches_selector(item: &JsObject, q: &Selector<'_>) -> bool {
    let mut parts = q.iter().rev();
    let Some(&(mut rel, last)) = parts.next() else {
        return false;
    };
    if !matches_compound(item, last) {
        return false;
    }
    if parts.len() == 0 {
        return true;
    }
    // Keep all matching ancestors or siblings. A closer match can fail
    // the next child or adjacent-sibling constraint.
    let mut candidates = vec![item.clone()];
    for &(next, part) in parts {
        let mut seen = std::collections::HashSet::new();
        let mut matched = Vec::new();
        for mut current in candidates {
            loop {
                let other = if matches!(rel, '+' | '~') {
                    sibling(&current, false, true)
                } else {
                    parent(&current)
                };
                let Some(other) = other else {
                    break;
                };
                if !seen.insert(other.clone()) {
                    break;
                }
                if kind(&other) == 1 && matches_compound(&other, part) {
                    matched.push(other.clone());
                }
                if matches!(rel, '>' | '+') {
                    break;
                }
                current = other;
            }
        }
        if matched.is_empty() {
            return false;
        }
        candidates = matched;
        rel = next;
    }
    true
}
fn matches_compound(item: &JsObject, q: &str) -> bool {
    let (q, invert) = if let Some(sub) = q.strip_prefix(":not(").and_then(|s| s.strip_suffix(')')) {
        (sub.trim(), true)
    } else {
        (q, false)
    };
    let mut rest = q;
    if q.is_empty() {
        return false;
    }
    let tag_end = q.find(['.', '#', '[', ':']).unwrap_or(q.len());
    let tag = &q[..tag_end];
    if !tag.is_empty()
        && tag != "*"
        && !get(item, |n| {
            n.name.to_std_string_lossy().eq_ignore_ascii_case(tag)
        })
    {
        return invert;
    }
    rest = &rest[tag_end..];
    while !rest.is_empty() {
        if let Some(s) = rest.strip_prefix(':') {
            let end = s.find(['.', '#', '[', ':']).unwrap_or(s.len());
            if !(if &s[..end] == "defined" {
                custom::defined(item)
            } else {
                validity::matches(item, &s[..end])
            }) {
                return invert;
            }
            rest = &s[end..];
        } else if let Some(s) = rest.strip_prefix('[') {
            let Some((body, end)) = s.split_once(']') else {
                return false;
            };
            let (key, value) = body
                .split_once('=')
                .map(|(k, v)| (k.trim(), Some(v.trim().trim_matches(['\'', '"']))))
                .unwrap_or((body.trim(), None));
            if !attr(item, &key.to_ascii_lowercase())
                .is_some_and(|v| value.is_none_or(|expected| v == expected))
            {
                return invert;
            }
            rest = end;
        } else {
            let id = rest.starts_with('#');
            if !id && !rest.starts_with('.') {
                return false;
            }
            rest = &rest[1..];
            let end = rest.find(['.', '#', '[', ':']).unwrap_or(rest.len());
            let value = &rest[..end];
            let hit = if id {
                attr(item, "id").is_some_and(|v| v == value)
            } else {
                attr(item, "class").is_some_and(|v| {
                    v.to_std_string_lossy()
                        .split_ascii_whitespace()
                        .any(|c| c == value)
                })
            };
            if !hit {
                return invert;
            }
            rest = &rest[end..];
        }
    }
    !invert
}

fn bind(
    proto: &JsObject,
    methods: &[(&'static str, usize)],
    keys: &[&'static str],
    cx: &mut Context,
) -> JsResult<()> {
    for &(name, len) in methods {
        let func = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                method(name, &node(this)?, args, cx)
            }),
        )
        .name(name)
        .length(len)
        .build();
        proto.define_property_or_throw(
            JsString::from(name),
            PropertyDescriptor::builder()
                .value(func)
                .configurable(true)
                .enumerable(true)
                .writable(true),
            cx,
        )?;
    }
    for &key in keys {
        let getter = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, _, cx| read(&node(this)?, key, cx)),
        )
        .build();
        let mut d = PropertyDescriptor::builder()
            .get(getter)
            .enumerable(true)
            .configurable(true);
        if (key == "name" && !keys.contains(&"ownerElement"))
            || matches!(
                key,
                "slot"
                    | "textContent"
                    | "innerText"
                    | "nodeValue"
                    | "value"
                    | "style"
                    | "data"
                    | "id"
                    | "title"
                    | "className"
                    | "type"
                    | "text"
                    | "alt"
                    | "src"
                    | "media"
                    | "href"
                    | "integrity"
                    | "crossOrigin"
                    | "referrerPolicy"
                    | "width"
                    | "height"
                    | "open"
                    | "noModule"
                    | "defer"
                    | "language"
                    | "charset"
                    | "classList"
                    | "adoptedStyleSheets"
                    | "innerHTML"
                    | "outerHTML"
            )
        {
            let setter = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    write(&node(this)?, key, args.get_or_undefined(0), cx)
                }),
            )
            .length(1)
            .build();
            d = d.set(setter);
        }
        proto.define_property_or_throw(JsString::from(key), d, cx)?;
    }
    Ok(())
}
fn prototype(
    name: &'static str,
    kind: u8,
    base: &JsObject,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let mut b = ConstructorBuilder::new(
        cx,
        NativeFunction::from_copy_closure(move |target, args, cx| {
            if !target.is_undefined() && name.starts_with("HTML") && name.ends_with("Element") {
                return custom::construct(target, name, cx);
            }
            if !target.is_undefined() && name == "CSSStyleSheet" {
                return sheets::rules::construct(args, cx);
            }
            if !target.is_undefined() && kind == 9 {
                let doc = document(cx).build();
                update(&doc, |n| n.xml = true);
                doc.downcast_mut::<Target>().unwrap().parent = None;
                bind(&doc, &[("createCDATASection", 1)], &[], cx)?;
                return Ok(doc.into());
            }
            if target.is_undefined() || !matches!(kind, 3 | 8 | 11) {
                return Err(invalid("Illegal constructor"));
            }
            let doc = cx
                .global_object()
                .get(js_string!("document"), cx)?
                .as_object();
            let text = if kind != 11 && !args.get_or_undefined(0).is_undefined() {
                args[0].to_string(cx)?
            } else {
                JsString::default()
            };
            Ok(chars(kind, text, doc, cx).into())
        }),
    );
    b.name(name).property(
        boa_engine::JsSymbol::to_string_tag(),
        JsString::from(name),
        Attribute::CONFIGURABLE,
    );
    if name == "HTMLScriptElement" {
        // Report only the types whose evaluators are available here.
        b.static_method(
            NativeFunction::from_fn_ptr(|_, args, cx| {
                let typ = required(args, 0)?.to_string(cx)?;
                Ok((typ == "classic" || typ == "module" || typ == "importmap").into())
            }),
            js_string!("supports"),
            1,
        );
    }
    if kind == 0 {
        for (key, num) in [
            ("ELEMENT_NODE", 1),
            ("TEXT_NODE", 3),
            ("CDATA_SECTION_NODE", 4),
            ("PROCESSING_INSTRUCTION_NODE", 7),
            ("COMMENT_NODE", 8),
            ("DOCUMENT_NODE", 9),
            ("DOCUMENT_TYPE_NODE", 10),
            ("DOCUMENT_FRAGMENT_NODE", 11),
        ] {
            b.static_property(JsString::from(key), num, Attribute::ENUMERABLE)
                .property(JsString::from(key), num, Attribute::ENUMERABLE);
        }
    }
    let class = b.build();
    class.prototype().set_prototype(Some(base.clone()));
    cx.register_global_property(
        JsString::from(name),
        class.constructor(),
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )?;
    Ok(class.prototype())
}
pub(super) fn install(host: JsObject, cx: &mut Context) -> JsResult<Prototypes> {
    mutations::install(cx)?;
    parser::install(cx)?;
    range::install(cx)?;
    indexed::install(cx)?;
    geometry::install(cx)?;
    attributes::install(cx)?;
    let node = prototype("Node", 0, &host, cx)?;
    let attribute = prototype("Attr", 2, &node, cx)?;
    bind(
        &attribute,
        &[],
        &[
            "name",
            "localName",
            "prefix",
            "namespaceURI",
            "value",
            "ownerElement",
            "specified",
        ],
        cx,
    )?;
    let element = prototype("Element", 1, &node, cx)?;
    let html_element = prototype("HTMLElement", 255, &element, cx)?;
    bind(&html_element, &[], &["title"], cx)?;
    let select = prototype("HTMLSelectElement", 1, &html_element, cx)?;
    let option = prototype("HTMLOptionElement", 1, &html_element, cx)?;
    let optgroup = prototype("HTMLOptGroupElement", 1, &html_element, cx)?;
    let form = prototype("HTMLFormElement", 1, &html_element, cx)?;
    let (node_list, html_collection) = lists::install(cx)?;
    let options = prototype("HTMLOptionsCollection", 255, &html_collection, cx)?;
    let mut controls = validity::install(&html_element, &select, &form, cx)?;
    for (tag, name) in [
        ("P", "HTMLParagraphElement"),
        ("DIV", "HTMLDivElement"),
        ("SPAN", "HTMLSpanElement"),
    ] {
        controls.insert(tag, prototype(name, 1, &html_element, cx)?);
    }
    custom::install(&html_element, cx)?;
    select::install(&select, &option, &optgroup, &form, &options, cx)?;
    let body = prototype("HTMLBodyElement", 1, &html_element, cx)?;
    let offscreen = canvas::install(&host, cx)?;
    let image = prototype("HTMLImageElement", 1, &html_element, cx)?;
    bind(
        &image,
        &[("decode", 0)],
        &[
            "src",
            "alt",
            "crossOrigin",
            "referrerPolicy",
            "width",
            "height",
            "currentSrc",
            "complete",
            "naturalWidth",
            "naturalHeight",
        ],
        cx,
    )?;
    pictures::install(&image, cx)?;
    let canvas = prototype("HTMLCanvasElement", 1, &html_element, cx)?;
    bind(
        &canvas,
        &[
            ("getContext", 1),
            ("toDataURL", 0),
            ("toBlob", 1),
            ("transferControlToOffscreen", 0),
        ],
        &["width", "height"],
        cx,
    )?;
    let details = prototype("HTMLDetailsElement", 1, &html_element, cx)?;
    bind(&details, &[], &["open"], cx)?;
    handler(&details, "toggle", cx)?;
    let anchor = prototype("HTMLAnchorElement", 1, &html_element, cx)?;
    let area = prototype("HTMLAreaElement", 1, &html_element, cx)?;
    bind(&anchor, &[], &["href"], cx)?;
    bind(&area, &[], &["href"], cx)?;
    let script = prototype("HTMLScriptElement", 1, &html_element, cx)?;
    bind(
        &script,
        &[],
        &[
            "text",
            "src",
            "integrity",
            "crossOrigin",
            "referrerPolicy",
            "noModule",
            "defer",
            "language",
            "charset",
        ],
        cx,
    )?;
    let doc = prototype("Document", 9, &node, cx)?;
    let fragment = prototype("DocumentFragment", 11, &node, cx)?;
    let shadow = prototype("ShadowRoot", 255, &fragment, cx)?;
    bind(
        &shadow,
        &[],
        &[
            "host",
            "mode",
            "delegatesFocus",
            "slotAssignment",
            "clonable",
            "serializable",
            "innerHTML",
            "activeElement",
        ],
        cx,
    )?;
    let (css_sheet, sheet_list) = sheets::install(cx)?;
    let style_element = prototype("HTMLStyleElement", 255, &html_element, cx)?;
    bind(&style_element, &[], &["sheet", "media"], cx)?;
    for proto in [&doc, &shadow] {
        bind(proto, &[], &["styleSheets", "adoptedStyleSheets"], cx)?;
    }
    handler(&shadow, "slotchange", cx)?;
    for proto in [&shadow, &element] {
        bind(proto, &[("setHTMLUnsafe", 1)], &[], cx)?;
    }
    bind(
        &element,
        &[
            ("animate", 1),
            ("getAnimations", 0),
            ("getBoundingClientRect", 0),
            ("getClientRects", 0),
            ("insertAdjacentHTML", 2),
            ("insertAdjacentText", 2),
            ("insertAdjacentElement", 2),
        ],
        &[
            "clientLeft",
            "clientTop",
            "clientHeight",
            "clientWidth",
            "scrollWidth",
            "scrollHeight",
        ],
        cx,
    )?;
    bind(
        &html_element,
        &[],
        &[
            "offsetWidth",
            "offsetHeight",
            "offsetTop",
            "offsetLeft",
            "offsetParent",
        ],
        cx,
    )?;
    bind(&element, &[("attachShadow", 1)], &["shadowRoot"], cx)?;
    bind(
        &doc,
        &[("adoptNode", 1), ("importNode", 1)],
        &["defaultView"],
        cx,
    )?;
    let character = prototype("CharacterData", 255, &node, cx)?;
    let text = prototype("Text", 3, &character, cx)?;
    let slot = prototype("HTMLSlotElement", 255, &html_element, cx)?;
    bind(
        &slot,
        &[("assign", 0), ("assignedNodes", 0), ("assignedElements", 0)],
        &["name"],
        cx,
    )?;
    bind(&element, &[], &["assignedSlot", "slot"], cx)?;
    bind(&text, &[], &["assignedSlot"], cx)?;
    let comment = prototype("Comment", 8, &character, cx)?;
    bind(&text, &[("splitText", 1)], &[], cx)?;
    for p in [&text, &comment] {
        bind(
            p,
            &[
                ("appendData", 1),
                ("deleteData", 2),
                ("insertData", 2),
                ("replaceData", 3),
                ("substringData", 2),
            ],
            &["length"],
            cx,
        )?;
    }
    bind(
        &node,
        &[
            ("appendChild", 1),
            ("insertBefore", 2),
            ("replaceChild", 2),
            ("removeChild", 1),
            ("contains", 1),
            ("getRootNode", 0),
            ("cloneNode", 0),
            ("normalize", 0),
            ("hasChildNodes", 0),
        ],
        &[
            "baseURI",
            "nodeName",
            "nodeType",
            "nodeValue",
            "ownerDocument",
            "parentNode",
            "parentElement",
            "nextSibling",
            "previousSibling",
            "firstChild",
            "lastChild",
            "childNodes",
            "textContent",
            "isConnected",
        ],
        cx,
    )?;
    for p in [&element, &fragment, &doc] {
        bind(
            p,
            &[
                ("moveBefore", 2),
                ("append", 0),
                ("prepend", 0),
                ("replaceChildren", 0),
                ("querySelector", 1),
                ("querySelectorAll", 1),
            ],
            &[
                "children",
                "childElementCount",
                "firstElementChild",
                "lastElementChild",
            ],
            cx,
        )?;
    }
    for p in [&fragment, &doc] {
        bind(p, &[("getElementById", 1)], &[], cx)?;
    }
    for p in [&element, &doc] {
        bind(
            p,
            &[
                ("getElementsByTagName", 1),
                ("getElementsByTagNameNS", 2),
                ("getElementsByClassName", 1),
            ],
            &[],
            cx,
        )?;
    }
    bind(
        &node,
        &[
            ("before", 0),
            ("after", 0),
            ("replaceWith", 0),
            ("remove", 0),
        ],
        &[
            "nextElementSibling",
            "previousElementSibling",
            "data",
            "target",
        ],
        cx,
    )?;
    bind(
        &element,
        &[
            ("computedStyleMap", 0),
            ("matches", 1),
            ("focus", 0),
            ("blur", 0),
            ("getAttributeNames", 0),
            ("hasAttributes", 0),
            ("toggleAttribute", 1),
            ("getAttributeNode", 1),
            ("getAttributeNodeNS", 2),
            ("setAttributeNode", 1),
            ("setAttributeNodeNS", 1),
            ("removeAttributeNode", 1),
            ("getAttributeNS", 2),
            ("hasAttributeNS", 2),
            ("setAttributeNS", 3),
            ("removeAttributeNS", 2),
            ("getAttribute", 1),
            ("setAttribute", 2),
            ("hasAttribute", 1),
            ("removeAttribute", 1),
        ],
        &[
            "style",
            "attributeStyleMap",
            "tagName",
            "localName",
            "prefix",
            "namespaceURI",
            "id",
            "className",
            "attributes",
            "classList",
            "type",
            "innerText",
            "innerHTML",
            "outerHTML",
            "content",
        ],
        cx,
    )?;
    bind(
        &doc,
        &[
            ("createAttribute", 1),
            ("createAttributeNS", 2),
            ("createElement", 1),
            ("createElementNS", 2),
            ("createRange", 0),
            ("createTextNode", 1),
            ("createDocumentFragment", 0),
            ("createComment", 1),
            ("createProcessingInstruction", 2),
        ],
        &[
            "body",
            "activeElement",
            "head",
            "documentElement",
            "documentURI",
            "URL",
            "contentType",
            "compatMode",
            "doctype",
            "currentScript",
            "scripts",
        ],
        cx,
    )?;
    let implementation = ObjectInitializer::new(cx)
        .function(
            NativeFunction::from_fn_ptr(|_, args, cx| {
                let name = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                required(args, 2)?;
                let doc = cx
                    .global_object()
                    .get(js_string!("document"), cx)?
                    .as_object();
                Ok(make(10, &name, JsString::default(), doc, cx).into())
            }),
            js_string!("createDocumentType"),
            3,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, cx| {
                let q = required(args, 1)?;
                let tag = if q.is_null_or_undefined() {
                    String::new()
                } else {
                    q.to_string(cx)?.to_std_string_lossy()
                };
                let doc = document(cx).build();
                update(&doc, |n| n.xml = true);
                doc.downcast_mut::<Target>().unwrap().parent = None;
                bind(&doc, &[("createCDATASection", 1)], &[], cx)?;
                if let Some(dt) = args.get(2).filter(|v| !v.is_null_or_undefined()) {
                    let dt = self::node(dt)?;
                    if kind(&dt) != 10 {
                        return Err(invalid("Expected DocumentType"));
                    }
                    edit::replace_all(&doc, vec![dt], cx)?;
                }
                if !tag.is_empty() {
                    edit::link(&doc, &self::element(&tag, Some(doc.clone()), cx));
                }
                Ok(doc.into())
            }),
            js_string!("createDocument"),
            2,
        )
        .function(
            NativeFunction::from_fn_ptr(|_, args, cx| {
                let title = args.first().map(|v| v.to_string(cx)).transpose()?;
                Ok(secondary_document(title, cx)?.into())
            }),
            js_string!("createHTMLDocument"),
            0,
        )
        .build();
    doc.create_data_property_or_throw(js_string!("implementation"), implementation, cx)?;
    Ok(Prototypes {
        node_list,
        attribute,
        html_collection,
        node,
        element,
        body,
        select,
        controls,
        option,
        optgroup,
        form,
        options,
        anchor,
        area,
        script,
        details,
        image,
        canvas,
        offscreen,
        fragment,
        css_sheet,
        sheet_list,
        style_element,
        slot,
        shadow,
        html_element,
        text,
        comment,
        doc,
    })
}
