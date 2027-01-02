// Blink Element::attachShadow, Node::ShadowIncludingRoot and TreeScope.
// A root has a host, but never a parent. Ordinary descendant traversal
// (including selector matching and mutation observers) stays in one tree.
use super::*;

#[derive(Clone, Trace, Finalize)]
pub(in crate::events) struct Root {
    pub host: JsObject,
    pub closed: bool,
    delegates: bool,
    pub(super) manual: bool,
    serializable: bool,
    clonable: bool,
    declarative: bool,
}

pub(in crate::events) fn info(o: &JsObject) -> Option<Box<Root>> {
    get(o, |n| n.shadow.clone())
}
pub(super) fn host(o: &JsObject) -> Option<JsObject> {
    get(o, |n| n.shadow.as_ref().map(|r| r.host.clone()))
}
pub(super) fn including_root(o: &JsObject) -> JsObject {
    let mut cur = root(o);
    while let Some(h) = host(&cur) {
        cur = root(&h)
    }
    cur
}
pub(super) fn connected(o: &JsObject) -> bool {
    kind(&including_root(o)) == 9
}
pub(super) fn includes(a: &JsObject, b: &JsObject) -> bool {
    let mut cur = Some(b.clone());
    while let Some(n) = cur {
        if n == *a {
            return true;
        }
        cur = parent(&n).or_else(|| host(&n));
    }
    false
}
pub(super) fn root_node(o: &JsObject, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if v.is_null_or_undefined() {
        return Ok(root(o).into());
    }
    let dict = v
        .as_object()
        .ok_or_else(|| invalid("Expected GetRootNodeOptions"))?;
    let composed = dict.get(js_string!("composed"), cx)?.to_boolean();
    Ok(if composed { including_root(o) } else { root(o) }.into())
}

fn valid_host(name: &str) -> bool {
    matches!(
        name,
        "article"
            | "aside"
            | "blockquote"
            | "body"
            | "div"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "nav"
            | "main"
            | "p"
            | "section"
            | "span"
    )
}
fn custom_name(name: &str) -> bool {
    name.starts_with(|c:char| c.is_ascii_lowercase()) && name.contains('-')
    && !matches!(name,"annotation-xml"|"color-profile"|"font-face"|"font-face-src"|"font-face-uri"|"font-face-format"|"font-face-name"|"missing-glyph")
    && name.chars().all(|c|matches!(c,'-'|'.'|'0'..='9'|'_'|'a'..='z'|'\u{B7}'|'\u{C0}'..='\u{D6}'|'\u{D8}'..='\u{F6}'|'\u{F8}'..='\u{37D}'|'\u{37F}'..='\u{1FFF}'|'\u{200C}'..='\u{200D}'|'\u{203F}'..='\u{2040}'|'\u{2070}'..='\u{218F}'|'\u{2C00}'..='\u{2FEF}'|'\u{3001}'..='\u{D7FF}'|'\u{F900}'..='\u{FDCF}'|'\u{FDF0}'..='\u{FFFD}'|'\u{10000}'..='\u{EFFFF}'))
}
fn create(data: Root, cx: &mut Context) -> JsObject {
    let root = chars(11, JsString::default(), owner(&data.host), cx);
    root.set_prototype(Some(
        cx.get_data::<State>().unwrap().prototypes.shadow.clone(),
    ));
    update(&data.host, |n| n.attached = Some(root.clone()));
    update(&root, |n| n.shadow = Some(Box::new(data)));
    root
}
fn can_host(o: &JsObject) -> bool {
    get(o, |n| {
        let name = n.local_name().to_std_string_lossy();
        n.kind == 1 && n.html() && (valid_host(&name) || custom_name(&name))
    })
}

// Consume only freshly parsed templates, never user-inserted templates or
// fragments created by innerHTML. The walker also visits inert template
// contents, which are separate fragments in both parsers.
pub(super) fn declarative(nodes: &[JsObject], cx: &mut Context) -> JsResult<()> {
    let mut stack = nodes.iter().rev().cloned().collect::<Vec<_>>();
    while let Some(t) = stack.pop() {
        if !select::tag(&t, "TEMPLATE") {
            continue;
        }
        let content = parser::contents(&t, cx);
        let nested = descendants(&content)
            .filter(|c| select::tag(c, "TEMPLATE"))
            .collect::<Vec<_>>();
        stack.extend(nested.into_iter().rev());
        let Some(mode) = attr(&t, "shadowrootmode") else {
            continue;
        };
        let mode = mode.to_std_string_lossy().to_ascii_lowercase();
        if !matches!(mode.as_str(), "open" | "closed") {
            continue;
        }
        let Some(host) = parent(&t).filter(|v| can_host(v) && get(v, |n| n.attached.is_none()))
        else {
            continue;
        };
        let data = Root {
            host: host.clone(),
            closed: mode == "closed",
            manual: false,
            declarative: true,
            clonable: select::has(&t, "shadowrootclonable"),
            serializable: select::has(&t, "shadowrootserializable"),
            delegates: select::has(&t, "shadowrootdelegatesfocus"),
        };
        let r = create(data, cx);
        edit::splice(&host, vec![], None, Some(t), false, cx)?;
        edit::replace_all(&r, vec![content], cx)?;
    }
    Ok(())
}
pub(super) fn attach(o: &JsObject, v: &JsValue, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) != 1 {
        return Err(invalid("Expected Element"));
    }
    let dict = v
        .as_object()
        .ok_or_else(|| invalid("Expected ShadowRootInit"))?;
    // Web IDL converts members in lexical order before checking the host.
    let clonable = dict.get(js_string!("clonable"), cx)?.to_boolean();
    let delegates = dict.get(js_string!("delegatesFocus"), cx)?.to_boolean();
    let mode = dict.get(js_string!("mode"), cx)?.to_string(cx)?;
    if mode != "open" && mode != "closed" {
        return Err(invalid("Invalid shadow root mode"));
    }
    let serializable = dict.get(js_string!("serializable"), cx)?.to_boolean();
    let slot = dict.get(js_string!("slotAssignment"), cx)?;
    let manual = if slot.is_undefined() {
        false
    } else {
        let name = slot.to_string(cx)?;
        if name != "manual" && name != "named" {
            return Err(invalid("Invalid slot assignment"));
        }
        name == "manual"
    };
    if !can_host(o) {
        return Err(event::exception("NotSupportedError", cx)?);
    }
    if let Some(r) = get(o, |n| n.attached.clone()) {
        if !info(&r).is_some_and(|s| s.declarative && s.closed == (mode == "closed")) {
            return Err(event::exception("NotSupportedError", cx)?);
        }
        update(&r, |n| n.shadow.as_mut().unwrap().declarative = false);
        edit::replace_all(&r, vec![], cx)?;
        return Ok(r.into());
    }
    Ok(create(
        Root {
            host: o.clone(),
            closed: mode == "closed",
            delegates,
            manual,
            serializable,
            clonable,
            declarative: false,
        },
        cx,
    )
    .into())
}
pub(super) fn read(o: &JsObject, key: &str) -> JsResult<JsValue> {
    if key == "shadowRoot" {
        if kind(o) != 1 {
            return Err(invalid("Expected Element"));
        }
        return Ok(nullable(
            get(o, |n| n.attached.clone()).filter(|r| info(r).is_some_and(|s| !s.closed)),
        ));
    }
    let data = info(o).ok_or_else(|| invalid("Expected ShadowRoot"))?;
    Ok(match key {
        "host" => data.host.clone().into(),
        "mode" => JsString::from(if data.closed { "closed" } else { "open" }).into(),
        "delegatesFocus" => data.delegates.into(),
        "slotAssignment" => JsString::from(if data.manual { "manual" } else { "named" }).into(),
        "serializable" => data.serializable.into(),
        "clonable" => data.clonable.into(),
        _ => unreachable!(),
    })
}
pub(super) fn copy(
    from: &JsObject,
    to: &JsObject,
    cx: &mut Context,
) -> Option<(JsObject, JsObject)> {
    let r = get(from, |n| n.attached.clone())?;
    let mut data = info(&r).filter(|s| s.clonable)?;
    data.host = to.clone();
    Some((r, create(*data, cx)))
}
pub(super) fn active(scope: &JsObject) -> Option<JsObject> {
    let mut current = validity::focused(&owner(scope)?)?;
    loop {
        let r = root(&current);
        if r == *scope {
            return Some(current);
        }
        current = host(&r)?;
    }
}
pub(super) fn adopt(child: &JsObject, doc: Option<JsObject>) {
    let mut stack = vec![child.clone()];
    while let Some(item) = stack.pop() {
        update(&item, |n| {
            n.owner = doc.clone();
            stack.extend(n.children.iter().cloned());
            stack.extend(n.attached.clone());
            for a in n.attrs.iter().filter_map(|e| e.node.as_ref()) {
                update(a, |v| v.owner = doc.clone());
            }
        })
    }
}
pub(super) fn transfer(
    doc: &JsObject,
    args: &[JsValue],
    import: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let child = node(required(args, 0)?)?;
    if kind(doc) != 9 {
        return Err(invalid("Expected Document"));
    }
    if kind(&child) == 9 || host(&child).is_some() {
        return Err(event::exception(
            if !import && kind(&child) == 11 {
                "HierarchyRequestError"
            } else {
                "NotSupportedError"
            },
            cx,
        )?);
    }
    let moved = if import {
        node(&copy_node(
            &child,
            args.get_or_undefined(1).to_boolean(),
            cx,
        )?)?
    } else {
        if let Some(p) = parent(&child) {
            edit::splice(&p, vec![], None, Some(child.clone()), false, cx)?;
        } else if let Some(el) = get(&child, |n| n.attr_owner.clone()) {
            attributes::call("removeAttributeNode", &el, args, cx)?;
        }
        child
    };
    adopt(&moved, Some(doc.clone()));
    Ok(moved.into())
}

// Resolve a related target against the listener's tree before any listener
// runs. Non-Node targets (including Window) have no shadow ancestors.
pub(in crate::events) fn retarget(source: &JsObject, against: &JsObject) -> JsObject {
    let mut v = source.clone();
    let is_node = |o: &JsObject| o.downcast_ref::<Target>().is_some_and(|d| d.dom.is_some());
    if !is_node(source) {
        return v;
    }
    let in_tree = is_node(against);
    loop {
        let r = root(&v);
        let Some(h) = host(&r) else { return v };
        if in_tree && includes(&r, against) {
            return v;
        }
        v = h;
    }
}

#[test]
#[ignore = "requires upstream/compare-shadow.sh"]
fn blink_shadow() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let cx = &mut realm.cx;
    let vectors =
        std::fs::read_to_string(std::env::var_os("BLINK_SHADOW_VECTORS").unwrap()).unwrap();
    let mut lines = vectors.lines().peekable();
    let mut names = 0;
    while let Some((name, want)) = lines.peek().and_then(|l| l.split_once(' ')) {
        assert_eq!(valid_host(name), want == "1", "{name}");
        names += 1;
        lines.next();
    }
    assert!(names >= 220);
    let mut options = vec![JsValue::undefined()];
    for composed in [false, true] {
        let obj = JsObject::with_object_proto(cx.intrinsics());
        obj.create_data_property_or_throw(js_string!("composed"), composed, cx)
            .unwrap();
        options.push(obj.into());
    }
    for attached in [false, true] {
        let doc = document(cx).build();
        let div = |cx: &mut Context| element("div", Some(doc.clone()), cx);
        let mut nodes = vec![if attached { doc.clone() } else { div(cx) }, div(cx)];
        edit::link(&nodes[0], &nodes[1]);
        for i in 0..16 {
            let r = create(
                Root {
                    host: nodes.last().unwrap().clone(),
                    closed: i % 2 == 1,
                    manual: false,
                    delegates: false,
                    clonable: false,
                    declarative: false,
                    serializable: false,
                },
                cx,
            );
            let a = div(cx);
            let b = div(cx);
            edit::link(&r, &a);
            edit::link(&a, &b);
            nodes.extend([r, a, b]);
        }
        for n in &nodes {
            assert_eq!(connected(n), attached);
            for option in &options {
                let want = lines.next().unwrap().parse::<usize>().unwrap();
                assert_eq!(
                    root_node(n, option, cx).unwrap().as_object().unwrap(),
                    nodes[want]
                );
            }
        }
    }
    assert!(lines.next().is_none());
    eprintln!("Blink matched {names} host names and 300 root lookups");
}
