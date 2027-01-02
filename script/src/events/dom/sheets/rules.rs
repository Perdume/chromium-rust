// Blink CSSStyleSheet, CSSRuleList, CSSGroupingRule and CSSStyleRule.
// The parent owns the ordered wrappers. A list retains only its parent,
// so both insertion and wholesale replacement preserve list identity.
mod keyframes;
mod media;
use super::*;
use boa_engine::object::builtins::JsPromise;
use serde_json::{Value, json};

#[derive(Trace, Finalize)]
enum Extra {
    None,
    Frames { proxy: JsObject, prefixed: bool },
    Namespace { prefix: String, uri: String },
}
#[derive(Trace, Finalize, JsData)]
pub(in crate::events::dom) struct Entry {
    extra: Extra,
    kind: u8, // 0 is a sheet, other values are internal Stylo rule types
    owner: Option<JsObject>,
    constructed: bool,
    disabled: bool,
    media: Vec<String>,
    media_list: Option<JsObject>,
    source: Option<String>,
    dirty: bool,
    parent: Option<JsObject>,
    head: String,
    body: String,
    style: Option<JsObject>,
    typed_style: Option<JsObject>,
    children: Vec<JsObject>,
    list: Option<JsObject>,
}
struct Classes {
    list: JsObject,
    base: JsObject,
    style: JsObject,
    media: JsObject,
    media_list: JsObject,
    nested: JsObject,
    font: JsObject,
    frames: JsObject,
    frame: JsObject,
    namespace: JsObject,
    supports: JsObject,
}
#[derive(Trace, Finalize, JsData)]
struct RuleList(JsObject);

fn view<R>(o: &JsObject, f: impl FnOnce(&Entry) -> R) -> R {
    f(&o.downcast_ref::<Entry>().unwrap())
}
fn edit<R>(o: &JsObject, f: impl FnOnce(&mut Entry) -> R) -> R {
    f(&mut o.downcast_mut::<Entry>().unwrap())
}
fn receiver(this: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    if let Some(o) = this.as_object().filter(|o| o.is::<Entry>()) {
        return Ok(o);
    }
    indexed::target::<Entry>(this, cx)
}
pub(in crate::events::dom) fn is_keyframe(o: &JsObject) -> bool {
    o.downcast_ref::<Entry>().is_some_and(|e| e.kind == 8)
}
fn parent_of(o: &JsObject) -> Option<JsObject> {
    view(o, |e| e.parent.clone())
}
fn root(o: &JsObject) -> JsObject {
    let mut r = o.clone();
    while let Some(p) = parent_of(&r) {
        r = p;
    }
    r
}
fn dirty(o: &JsObject, cx: &Context) {
    edit(&root(o), |e| e.dirty = true);
    cssom::invalidate(cx);
}
pub(in crate::events::dom) fn declarations(o: &JsObject) -> Option<String> {
    o.downcast_ref::<Entry>().map(|e| e.body.clone())
}
pub(in crate::events::dom) fn set_declarations(o: &JsObject, text: &str, cx: &Context) {
    edit(o, |e| e.body = text.to_owned());
    dirty(o, cx);
}
pub(super) fn create(
    owner: Option<JsObject>,
    media: String,
    disabled: bool,
    cx: &mut Context,
) -> JsObject {
    let proto = cx.get_data::<State>().unwrap().prototypes.css_sheet.clone();
    let source = owner.as_ref().map(|o| {
        children(o)
            .iter()
            .filter(|n| matches!(kind(n), 3 | 4))
            .map(|n| get(n, |v| v.text.to_std_string_lossy()))
            .collect()
    });
    let entry = Entry {
        constructed: owner.is_none(),
        owner,
        source,
        disabled,
        media: media::parse(&media, cx),
        media_list: None,
        kind: 0,
        dirty: false,
        parent: None,
        head: String::new(),
        body: String::new(),
        style: None,
        typed_style: None,
        extra: Extra::None,
        children: vec![],
        list: None,
    };
    ObjectInitializer::with_native_data_and_proto(entry, proto, cx).build()
}
pub(in crate::events::dom) fn construct(args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let mut media = String::new();
    let mut disabled = false;
    if let Some(options) = args.first().filter(|v| !v.is_null_or_undefined()) {
        let options = options
            .as_object()
            .ok_or_else(|| invalid("Expected CSSStyleSheetInit"))?;
        disabled = options.get(js_string!("disabled"), cx)?.to_boolean();
        let m = options.get(js_string!("media"), cx)?;
        if !m.is_undefined() {
            media = m.to_string(cx)?.to_std_string_lossy();
        }
    }
    Ok(create(None, media, disabled, cx).into())
}
pub(in crate::events::dom) fn detach(o: &JsObject) {
    if let Some(sheet) = update(o, |n| n.sheet.take()) {
        edit(&sheet, |e| e.owner = None);
    }
}
fn serialize(o: &JsObject) -> String {
    view(o, |e| {
        if let Some(source) = &e.source {
            return source.clone();
        }
        if let Extra::Frames { prefixed, .. } = &e.extra {
            return keyframes::text(&e.head, *prefixed, e.children.iter().map(serialize));
        }
        if e.kind == 8 {
            return rule_text(&e.head, &e.body, false, &[]);
        }
        if !matches!(e.kind, 0 | 1 | 4 | 12) {
            return e.body.clone();
        }
        let nested = e.children.iter().map(serialize).collect::<Vec<_>>();
        if e.kind == 0 {
            return nested.join("\n");
        }
        rule_text(&e.head, &e.body, e.kind != 1, &nested)
    })
}
pub(in crate::events::dom) fn override_text(o: &JsObject) -> Option<String> {
    let sheet = get(o, |n| n.sheet.clone())?;
    if view(&sheet, |e| e.disabled) {
        return Some(String::new());
    }
    view(&sheet, |e| e.dirty).then(|| serialize(&sheet))
}
pub(super) fn adopted(o: &JsObject) -> Option<Value> {
    let e = o.downcast_ref::<Entry>()?;
    (e.constructed && !e.disabled).then(|| json!([serialize(o), e.media.join(", ")]))
}
pub(super) fn is_sheet(o: &JsObject) -> bool {
    o.downcast_ref::<Entry>().is_some_and(|e| e.kind == 0)
}
pub(super) fn constructed(o: &JsObject) -> bool {
    o.downcast_ref::<Entry>().is_some_and(|e| e.constructed)
}
fn wrapper(v: &Value, parent: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    let kind = v["kind"].as_u64().ok_or_else(|| invalid("Missing rule"))? as u8;
    let classes = cx.get_data::<Classes>().unwrap();
    let proto = match kind {
        1 => &classes.style,
        4 => &classes.media,
        12 => &classes.supports,
        24 => &classes.nested,
        5 => &classes.font,
        7 => &classes.frames,
        8 => &classes.frame,
        10 => &classes.namespace,
        _ => &classes.base,
    }
    .clone();
    let mut head = v["head"].as_str().unwrap_or("").to_owned();
    let mut queries = vec![];
    if kind == 4 {
        let raw = head.trim_start_matches("@media ");
        queries = media::parse(raw, cx);
        // Preserve unsupported syntax from the full parser when our
        // matchMedia subset could only serialize a failing query.
        if !queries.iter().any(|q| q == "not all") {
            head = format!("@media {}", queries.join(", "));
        }
    }
    let rule = Entry {
        kind,
        parent: Some(parent.clone()),
        head,
        body: v["declarations"]
            .as_str()
            .or_else(|| v["text"].as_str())
            .unwrap_or("")
            .to_owned(),
        constructed: false,
        owner: None,
        source: None,
        disabled: false,
        media: queries,
        media_list: None,
        dirty: false,
        style: None,
        typed_style: None,
        extra: Extra::None,
        children: vec![],
        list: None,
    };
    let obj = ObjectInitializer::with_native_data_and_proto(rule, proto, cx).build();
    if kind == 7 {
        let proxy = indexed::wrap::<Entry>(obj.clone(), cx)?;
        edit(&obj, |e| {
            e.extra = Extra::Frames {
                proxy,
                prefixed: v["prefixed"] == true,
            }
        });
    } else if kind == 10 {
        let prefix = v["prefix"].as_str().unwrap_or("").to_owned();
        let uri = v["uri"].as_str().unwrap_or("").to_owned();
        edit(&obj, |e| e.extra = Extra::Namespace { prefix, uri });
    }
    if let Some(children) = v["rules"].as_array() {
        let items = children
            .iter()
            .map(|v| wrapper(v, &obj, cx))
            .collect::<JsResult<Vec<_>>>()?;
        edit(&obj, |e| e.children = items);
    }
    Ok(obj)
}
fn replace(o: &JsObject, text: String, cx: &mut Context) -> JsResult<()> {
    if !cssom::active(cx) {
        return Err(invalid("CSS parser unavailable"));
    }
    let reply = cssom::request(json!({"op":"sheet","css":text}))?;
    let entries = reply
        .as_array()
        .ok_or_else(|| invalid("Invalid stylesheet"))?
        .iter()
        .map(|r| wrapper(r, o, cx))
        .collect::<JsResult<Vec<_>>>()?;
    let old = edit(o, |e| {
        e.source = None;
        std::mem::replace(&mut e.children, entries)
    });
    for obj in old {
        edit(&obj, |e| e.parent = None);
    }
    Ok(())
}
fn ensure(o: &JsObject, cx: &mut Context) -> JsResult<()> {
    if let Some(text) = view(o, |e| e.source.clone()) {
        replace(o, text, cx)?;
    }
    Ok(())
}
fn list(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    ensure(o, cx)?;
    if let Some(list) = view(o, |e| e.list.clone()) {
        return Ok(list.into());
    }
    let proto = cx.get_data::<Classes>().unwrap().list.clone();
    let target =
        ObjectInitializer::with_native_data_and_proto(RuleList(o.clone()), proto, cx).build();
    let list = indexed::wrap::<RuleList>(target, cx)?;
    edit(o, |e| e.list = Some(list.clone()));
    Ok(list.into())
}
impl Indexed for RuleList {
    fn index(t: &JsObject, i: usize, _: &mut Context) -> Option<JsValue> {
        view(&t.downcast_ref::<Self>().unwrap().0, |e| {
            e.children.get(i).map(keyframes::public).map(Into::into)
        })
    }
    fn keys(t: &JsObject) -> (usize, Vec<JsString>) {
        (
            view(&t.downcast_ref::<Self>().unwrap().0, |e| e.children.len()),
            vec![],
        )
    }
}
fn mutate(o: &JsObject, name: &str, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let kind = view(o, |e| e.kind);
    if kind == 7 {
        return keyframes::mutate(o, name, args, cx);
    }
    if !cssom::active(cx)
        || !(kind == 0 || matches!(kind, 1 | 4 | 12) && matches!(name, "insertRule" | "deleteRule"))
    {
        return Err(invalid("Expected stylesheet or grouping rule"));
    }
    // Legacy CSSStyleSheet.addRule appends by default and returns -1.
    if name == "addRule" {
        let selector = args
            .get_or_undefined(0)
            .to_string(cx)?
            .to_std_string_lossy();
        let body = args
            .get_or_undefined(1)
            .to_string(cx)?
            .to_std_string_lossy();
        let index = if let Some(index) = args.get(2).filter(|i| !i.is_undefined()) {
            index.to_u32(cx)? as usize
        } else {
            ensure(o, cx)?;
            view(o, |e| e.children.len())
        };
        let text = JsString::from(format!("{selector} {{ {body} }}"));
        mutate(o, "insertRule", &[text.into(), index.into()], cx)?;
        return Ok((-1).into());
    }
    if name == "removeRule" {
        return mutate(o, "deleteRule", &[args.get_or_undefined(0).clone()], cx);
    }
    let value = if name == "deleteRule" {
        String::new()
    } else {
        required(args, 0)?.to_string(cx)?.to_std_string_lossy()
    };
    if matches!(name, "replaceSync" | "replace") {
        if !constructed(o) {
            return Err(event::exception("NotAllowedError", cx)?);
        }
        replace(o, value, cx)?;
        dirty(o, cx);
        return Ok(if name == "replace" {
            o.clone().into()
        } else {
            JsValue::undefined()
        });
    }
    let index = if name == "deleteRule" {
        required(args, 0)?.to_u32(cx)?
    } else {
        args.get_or_undefined(1).to_u32(cx)?
    } as usize;
    ensure(o, cx)?;
    let count = view(o, |e| e.children.len());
    if index > count || (index == count && name == "deleteRule") {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    if name == "deleteRule" {
        if view(o, |e| {
            view(&e.children[index], |r| r.kind == 10)
                && e.children
                    .iter()
                    .any(|r| view(r, |v| !matches!(v.kind, 3 | 10)))
        }) {
            return Err(event::exception("InvalidStateError", cx)?);
        }
        let removed = edit(o, |e| e.children.remove(index));
        edit(&removed, |e| e.parent = None);
        dirty(o, cx);
        return Ok(JsValue::undefined());
    }
    let mut depth = 0;
    let mut p = parent_of(o);
    while let Some(item) = p {
        depth += 1;
        p = parent_of(&item);
    }
    if depth >= 32 {
        return Err(invalid("Rule depth exceeded"));
    }
    let css = view(o, |e| {
        e.children
            .iter()
            .map(serialize)
            .collect::<Vec<_>>()
            .join("\n")
    });
    let reply = cssom::request(
        json!({"op":"insert","index":index,"css":css,"parent":view(o,|e|e.kind),"value":value}),
    )?;
    if let Some(error) = reply.as_str() {
        return Err(event::exception(
            match error {
                "HierarchyRequestError" => "HierarchyRequestError",
                "InvalidStateError" => "InvalidStateError",
                "IndexSizeError" => "IndexSizeError",
                _ => "SyntaxError",
            },
            cx,
        )?);
    }
    let item = wrapper(&reply, o, cx)?;
    edit(o, |e| e.children.insert(index, item));
    dirty(o, cx);
    Ok(index.into())
}
fn read(o: &JsObject, key: &str, cx: &mut Context) -> JsResult<JsValue> {
    let kind = view(o, |e| e.kind);
    Ok(match key {
        "name" if kind == 7 => JsString::from(view(o, |e| e.head.clone())).into(),
        "length" if kind == 7 => view(o, |e| e.children.len()).into(),
        "keyText" if kind == 8 => JsString::from(view(o, |e| e.head.clone())).into(),
        "prefix" | "namespaceURI" if kind == 10 => view(o, |e| match &e.extra {
            Extra::Namespace { prefix, uri } => JsString::from(if key == "prefix" {
                prefix.as_str()
            } else {
                uri.as_str()
            })
            .into(),
            _ => JsValue::undefined(),
        }),
        "cssRules" | "rules" => return list(o, cx),
        "ownerNode" => nullable(view(o, |e| e.owner.clone())),
        "href" | "ownerRule" => JsValue::null(),
        "title" => view(o, |e| e.owner.clone())
            .and_then(|n| attr(&n, "title"))
            .filter(|s| !s.is_empty())
            .map(Into::into)
            .unwrap_or_else(JsValue::null),
        "type" if kind == 0 => js_string!("text/css").into(),
        "type" => i32::from(if kind < 16 { kind } else { 0 }).into(),
        "cssText" => JsString::from(serialize(o)).into(),
        "selectorText" => JsString::from(view(o, |e| e.head.clone())).into(),
        "conditionText" => JsString::from(view(o, |e| {
            e.head.split_once(' ').map_or("", |p| p.1).to_owned()
        }))
        .into(),
        "parentRule" => nullable(
            parent_of(o)
                .filter(|p| view(p, |e| e.kind != 0))
                .as_ref()
                .map(keyframes::public),
        ),
        "parentStyleSheet" => nullable(
            parent_of(o)
                .map(|p| root(&p))
                .filter(|p| view(p, |e| e.kind == 0)),
        ),
        "disabled" => view(o, |e| e.disabled).into(),
        "media" if matches!(kind, 0 | 4) => return media::list(o, cx),
        "styleMap" if kind == 1 => {
            if let Some(v) = view(o, |e| e.typed_style.clone()) {
                return Ok(v.into());
            }
            let v = cssom::typed::writable(o, cx)?;
            edit(o, |e| e.typed_style = Some(v.clone()));
            v.into()
        }
        "style" if matches!(kind, 1 | 8 | 24) => {
            if let Some(s) = view(o, |e| e.style.clone()) {
                return Ok(s.into());
            }
            let style = cssom::rule_style(o, cx)?;
            edit(o, |e| e.style = Some(style.clone()));
            style.into()
        }
        _ => return Err(invalid("Invalid CSS receiver")),
    })
}
fn write(o: &JsObject, key: &str, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    match key {
        "name" if view(o, |e| e.kind == 7) => {
            let name = v.to_string(cx)?.to_std_string_lossy();
            edit(o, |e| e.head = name);
            dirty(o, cx);
        }
        "keyText" if is_keyframe(o) => keyframes::set_key(o, v, cx)?,
        "disabled" if view(o, |e| e.kind == 0) => {
            edit(o, |e| e.disabled = v.to_boolean());
            dirty(o, cx);
        }
        "media" if view(o, |e| matches!(e.kind, 0 | 4)) => media::set(o, v, cx)?,
        "style" if view(o, |e| matches!(e.kind, 1 | 8 | 24)) => {
            cssom::set_text(o, &v.to_string(cx)?, cx)?
        }
        "selectorText" if view(o, |e| e.kind == 1) => {
            let sel = v.to_string(cx)?.to_std_string_lossy();
            let scope = root(o);
            let css = view(&scope, |e| {
                e.children
                    .iter()
                    .filter(|r| view(r, |e| e.kind == 10))
                    .map(serialize)
                    .collect::<Vec<_>>()
            });
            let answer = cssom::request(
                json!({"op":"insert","css":css.join("\n"),"value":format!("{sel} {{}}"),"index":css.len()}),
            )?;
            if answer["kind"] == 1
                && let Some(head) = answer["head"].as_str()
            {
                edit(o, |e| e.head = head.to_owned());
                dirty(o, cx);
            }
        }
        "cssText" => {
            v.to_string(cx)?;
        }
        _ => return Err(invalid("Invalid CSS receiver")),
    }
    Ok(JsValue::undefined())
}
fn bind(
    proto: &JsObject,
    keys: &[&'static str],
    methods: &[&'static str],
    cx: &mut Context,
) -> JsResult<()> {
    for &key in keys {
        let getter = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, _, cx| {
                read(&receiver(this, cx)?, key, cx)
            }),
        )
        .build();
        let mut desc = PropertyDescriptor::builder()
            .configurable(true)
            .enumerable(true)
            .get(getter);
        if matches!(
            key,
            "media" | "style" | "disabled" | "selectorText" | "cssText" | "name" | "keyText"
        ) {
            let setter = FunctionObjectBuilder::new(
                cx.realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    write(&receiver(this, cx)?, key, args.get_or_undefined(0), cx)
                }),
            )
            .length(1)
            .build();
            desc = desc.set(setter);
        }
        proto.define_property_or_throw(JsString::from(key), desc, cx)?;
    }
    for &name in methods {
        let f = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                let result = receiver(this, cx).and_then(|o| mutate(&o, name, args, cx));
                if name == "replace" {
                    return Ok(match result {
                        Ok(v) => JsPromise::resolve(v, cx)?,
                        Err(e) => JsPromise::reject(e, cx)?,
                    }
                    .into());
                }
                result
            }),
        )
        .name(name)
        .length(1)
        .build();
        proto.create_data_property_or_throw(JsString::from(name), f, cx)?;
    }
    Ok(())
}
pub(super) fn install(
    sheet: &JsObject,
    css: &JsObject,
    base: &JsObject,
    cx: &mut Context,
) -> JsResult<()> {
    let list = prototype("CSSRuleList", 255, base, cx)?;
    super::list_bindings::<RuleList>(&list, cx)?;
    let rule = prototype("CSSRule", 255, base, cx)?;
    let group = prototype("CSSGroupingRule", 255, &rule, cx)?;
    let condition = prototype("CSSConditionRule", 255, &group, cx)?;
    let media = prototype("CSSMediaRule", 255, &condition, cx)?;
    let supports = prototype("CSSSupportsRule", 255, &condition, cx)?;
    let style = prototype("CSSStyleRule", 255, &group, cx)?;
    let ctor = rule
        .get(js_string!("constructor"), cx)?
        .as_object()
        .unwrap();
    for (key, n) in [
        ("STYLE_RULE", 1),
        ("CHARSET_RULE", 2),
        ("IMPORT_RULE", 3),
        ("MEDIA_RULE", 4),
        ("FONT_FACE_RULE", 5),
        ("PAGE_RULE", 6),
        ("KEYFRAMES_RULE", 7),
        ("KEYFRAME_RULE", 8),
        ("MARGIN_RULE", 9),
        ("NAMESPACE_RULE", 10),
        ("COUNTER_STYLE_RULE", 11),
        ("SUPPORTS_RULE", 12),
        ("FONT_FEATURE_VALUES_RULE", 14),
    ] {
        for o in [&rule, &ctor] {
            o.define_property_or_throw(
                JsString::from(key),
                PropertyDescriptor::builder()
                    .value(n)
                    .enumerable(true)
                    .writable(false)
                    .configurable(false),
                cx,
            )?;
        }
    }
    bind(
        sheet,
        &[
            "type",
            "href",
            "ownerNode",
            "parentStyleSheet",
            "title",
            "disabled",
            "media",
        ],
        &[],
        cx,
    )?;
    bind(
        css,
        &["ownerRule", "cssRules", "rules"],
        &[
            "insertRule",
            "deleteRule",
            "replace",
            "replaceSync",
            "addRule",
            "removeRule",
        ],
        cx,
    )?;
    bind(
        &rule,
        &["type", "cssText", "parentRule", "parentStyleSheet"],
        &[],
        cx,
    )?;
    bind(&group, &["cssRules"], &["insertRule", "deleteRule"], cx)?;
    bind(&condition, &["conditionText"], &[], cx)?;
    bind(&style, &["selectorText", "style", "styleMap"], &[], cx)?;
    bind(&media, &["media"], &[], cx)?;
    let media_list = media::install(base, cx)?;
    let nested = prototype("CSSNestedDeclarations", 255, &rule, cx)?;
    bind(&nested, &["style"], &[], cx)?;
    let font = prototype("CSSFontFaceRule", 255, &rule, cx)?;
    let frames = prototype("CSSKeyframesRule", 255, &rule, cx)?;
    let frame = prototype("CSSKeyframeRule", 255, &rule, cx)?;
    let namespace = prototype("CSSNamespaceRule", 255, &rule, cx)?;
    bind(
        &frames,
        &["cssRules", "name", "length"],
        &["appendRule", "deleteRule", "findRule"],
        cx,
    )?;
    bind(&frame, &["keyText", "style"], &[], cx)?;
    bind(&namespace, &["namespaceURI", "prefix"], &[], cx)?;
    cx.insert_data(Classes {
        frames,
        frame,
        namespace,
        media_list,
        nested,
        font,
        list,
        base: rule,
        media,
        supports,
        style,
    });
    Ok(())
}
// CSSStyleRule::cssText and CSSGroupingRule::AppendCSSTextForItems.
// Only indent each child at its start. The child's own internal newlines
// have already been emitted by its serializer.
fn rule_text(head: &str, body: &str, group: bool, children: &[String]) -> String {
    let mut rules = children.iter().filter(|s| !s.is_empty()).peekable();
    if !group && rules.peek().is_none() {
        return if body.is_empty() {
            format!("{head} {{ }}")
        } else {
            format!("{head} {{ {body} }}")
        };
    }
    let mut output = format!("{head} {{\n");
    for s in std::iter::once(body)
        .filter(|s| !s.is_empty())
        .chain(rules.map(String::as_str))
    {
        output.push_str("  ");
        output.push_str(s);
        output.push('\n');
    }
    output.push('}');
    output
}
#[test]
#[ignore = "requires upstream/compare-rules.sh"]
fn blink_rule_text() {
    let cases = std::fs::read_to_string(std::env::var("BLINK_RULE_VECTORS").unwrap()).unwrap();
    assert_eq!(cases.lines().count(), 896);
    for case in cases.lines() {
        let fields = case
            .split('\t')
            .map(|s| s.replace("\\n", "\n"))
            .collect::<Vec<_>>();
        assert_eq!(
            rule_text(
                &fields[0],
                &fields[1],
                fields[0].starts_with('@'),
                &fields[2..5]
            ),
            fields[5]
        );
    }
    println!("{} rule serializations", cases.lines().count());
}

pub(in crate::events::dom) fn media_text(o: &JsObject) -> Option<String> {
    get(o, |n| n.sheet.clone()).map(|sheet| view(&sheet, |e| e.media.join(", ")))
}
pub(in crate::events::dom) fn media_changed(o: &JsObject, cx: &Context) {
    if let Some(sheet) = get(o, |n| n.sheet.clone()) {
        let value = attr(o, "media").unwrap_or_default().to_std_string_lossy();
        edit(&sheet, |e| e.media = media::parse(&value, cx));
    }
}
