// Blink core/dom/{attr,element,named_node_map}.cc. See upstream/NOTICES.
use super::*;
use boa_engine::object::builtins::JsArray;
use std::collections::HashSet;

#[derive(Clone, Trace, Finalize)]
pub(super) struct Name {
    pub qualified: String,
    pub ns: String,
}
impl Name {
    fn plain(qualified: String) -> Self {
        Self {
            qualified,
            ns: String::new(),
        }
    }
    pub(super) fn local(&self) -> &str {
        if !self.ns.is_empty()
            && let Some((_, local)) = self.qualified.split_once(':')
        {
            return local;
        }
        &self.qualified
    }
    fn validate(&self, qualified: bool, cx: &mut Context) -> JsResult<()> {
        let q = self.qualified.as_str();
        if q.is_empty() || q.contains([' ', '\n', '\t', '\r', '\x0c', '/', '>', '=', '\0']) {
            return Err(event::exception("InvalidCharacterError", cx)?);
        }
        if qualified {
            let prefix = q.split_once(':').map(|(p, _)| p);
            if q.starts_with(':') || q.ends_with(':') || q.matches(':').count() > 1 {
                return Err(event::exception("InvalidCharacterError", cx)?);
            }
            if (prefix.is_some() && self.ns.is_empty())
                || (prefix == Some("xml") && self.ns != "http://www.w3.org/XML/1998/namespace")
                || ((prefix == Some("xmlns") || q == "xmlns")
                    != (self.ns == "http://www.w3.org/2000/xmlns/"))
            {
                return Err(event::exception("NamespaceError", cx)?);
            }
        }
        Ok(())
    }
}

// Storage order is observable. Attr nodes are materialized only on demand.
#[derive(Clone, Trace, Finalize)]
pub(super) struct Entry {
    pub name: Name,
    pub value: JsString,
    pub node: Option<JsObject>,
}
#[cfg(test)]
impl Entry {
    pub(super) fn plain(key: String, value: JsString) -> Self {
        Self {
            name: Name::plain(key),
            value,
            node: None,
        }
    }
}
fn html(o: &JsObject) -> bool {
    get(o, Node::html) && !owner(o).is_some_and(|d| get(&d, |n| n.xml))
}
fn position(o: &JsObject, ns: &str, local: &str) -> Option<usize> {
    get(o, |n| {
        n.attrs
            .iter()
            .position(|e| e.name.ns == ns && e.name.local() == local)
    })
}
// AttributeCollection::FindHinted searches unprefixed local names first.
// Only the fallback for actual prefixes is always case sensitive.
fn by_name(o: &JsObject, hint: &str, original: &str) -> Option<usize> {
    get(o, |n| {
        let prefixed = |e: &Entry| !e.name.ns.is_empty() && e.name.qualified.contains(':');
        n.attrs
            .iter()
            .position(|e| !prefixed(e) && e.name.qualified == hint)
            .or_else(|| {
                n.attrs
                    .iter()
                    .position(|e| prefixed(e) && e.name.qualified == original)
            })
    })
}
pub(super) fn attr(o: &JsObject, key: &str) -> Option<JsString> {
    get(o, |n| {
        n.attrs
            .iter()
            .find(|e| e.name.ns.is_empty() && e.name.qualified == key)
            .map(|e| e.value.clone())
    })
}
pub(super) fn parsed(o: &JsObject, ns: String, q: String, value: JsString) {
    let name = Name { ns, qualified: q };
    if position(o, &name.ns, name.local()).is_none() {
        update(o, |n| {
            n.attrs.push(Entry {
                name,
                value,
                node: None,
            })
        });
    }
}
pub(super) fn set_attr(o: &JsObject, key: String, value: Option<JsString>) {
    let i = position(o, "", &key);
    store(o, i, Name::plain(key), value, None)
}
fn store(
    o: &JsObject,
    i: Option<usize>,
    name: Name,
    value: Option<JsString>,
    replacement: Option<JsObject>,
) {
    let doc = owner(o);
    update(o, |n| {
        if let Some(i) = i {
            let entry = &mut n.attrs[i];
            if replacement.is_none()
                && let Some(value) = &value
            {
                // setAttributeNS changes the value but preserves an existing prefix.
                entry.value = value.clone();
                if let Some(a) = &entry.node {
                    update(a, |v| v.text = value.clone());
                }
                return;
            }
            if let Some(a) = &entry.node {
                update(a, |v| v.attr_owner = None);
            }
            if value.is_none() {
                n.attrs.remove(i);
                return;
            }
        }
        if let Some(value) = value {
            if let Some(a) = &replacement {
                update(a, |v| {
                    v.attr_owner = Some(o.clone());
                    v.owner = doc;
                });
            }
            let entry = Entry {
                name,
                value,
                node: replacement,
            };
            if let Some(i) = i {
                // Element::SetAttributeInternal updates the value in place.
                // A replacement Attr may expose a different prefix, while
                // the stored name remains the key for qualified lookups.
                n.attrs[i].node = entry.node.clone();
                n.attrs[i].value = entry.value.clone();
            } else {
                n.attrs.push(entry);
            }
        }
    });
}
fn new_attr(doc: Option<JsObject>, name: &Name, value: JsString, cx: &mut Context) -> JsObject {
    let a = make(2, &name.qualified, value, doc, cx);
    update(&a, |n| {
        n.namespace = (!name.ns.is_empty()).then(|| JsString::from(name.ns.as_str()));
        if !name.ns.is_empty() {
            n.qualified = Some(n.name.clone());
        }
    });
    a
}
fn ensure(o: &JsObject, i: usize, cx: &mut Context) -> JsObject {
    if let Some(a) = get(o, |n| n.attrs[i].node.clone()) {
        return a;
    }
    let (name, value) = get(o, |n| (n.attrs[i].name.clone(), n.attrs[i].value.clone()));
    let a = new_attr(owner(o), &name, value, cx);
    update(&a, |n| n.attr_owner = Some(o.clone()));
    update(o, |n| n.attrs[i].node = Some(a.clone()));
    a
}
pub(super) fn change_attr(
    o: &JsObject,
    key: String,
    value: Option<JsString>,
    cx: &mut Context,
) -> JsResult<()> {
    change(o, Name::plain(key), value, None, cx)
}
fn change(
    o: &JsObject,
    name: Name,
    value: Option<JsString>,
    replacement: Option<JsObject>,
    cx: &mut Context,
) -> JsResult<()> {
    let key = name.local();
    let i = position(o, &name.ns, key);
    if i.is_none() && value.is_none() {
        return Ok(());
    }
    let old = i.map(|i| get(o, |n| n.attrs[i].value.clone()));
    let plain = name.ns.is_empty();
    let selection = (plain && matches!(key, "selected" | "size" | "multiple"))
        .then(|| (key.to_owned(), old.is_some() != value.is_some()));
    if plain && key == "open" && old.is_some() != value.is_some() && get(o, |n| n.name == "DETAILS")
    {
        queue_toggle(o, old.is_some(), cx);
    }
    Change {
        attribute: Some(key),
        namespace: (!plain).then_some(name.ns.as_str()),
        old: old.clone(),
        ..Change::default()
    }
    .enqueue(o, cx)?;
    let prepare =
        plain && key == "src" && value.is_some() && get(o, |n| n.html() && n.name == "SCRIPT");
    let resize = plain && matches!(key, "width" | "height") && canvas::is_canvas(o);
    let load = plain && key == "src" && get(o, |n| n.html() && n.image.is_some());
    let restyle = plain && key == "style";
    let checkable =
        (plain && matches!(key, "type" | "checked" | "name" | "form") && select::tag(o, "INPUT"))
            .then(|| key.to_owned());
    let mut slots = slots::Snapshot::default();
    if plain
        && key == "slot"
        && let Some(p) = parent(o)
    {
        slots.watch(&p)
    }
    if plain && key == "name" && select::tag(o, "SLOT") {
        slots.watch(o)
    }
    let reaction = get(o, |n| n.custom.is_some()).then(|| (name.clone(), value.clone()));
    store(o, i, name, value, replacement);
    slots.signal(cx);
    if let Some(key) = checkable {
        validity::checkable::changed(o, &key);
    }
    if let Some((key, changed)) = selection {
        select::attribute(o, &key, changed);
    }
    if restyle && !cssom::active(cx) {
        inline::refresh(o, cx)?;
    }
    if load {
        pictures::changed(o, cx)?;
    }
    if resize {
        canvas::reset(o);
    }
    if prepare {
        scripts::inserted(o, &[], cx);
    }
    if let Some((name, value)) = reaction {
        custom::attribute(o, &name, old, value, cx)
    }
    Ok(())
}
fn node_name(a: &JsObject) -> Name {
    get(a, |n| Name {
        qualified: n.name.to_std_string_lossy(),
        ns: n
            .namespace
            .as_ref()
            .map(JsString::to_std_string_lossy)
            .unwrap_or_default(),
    })
}
pub(super) fn set_value(a: &JsObject, text: JsString, cx: &mut Context) -> JsResult<()> {
    if let Some(o) = get(a, |n| n.attr_owner.clone()) {
        change(&o, node_name(a), Some(text), None, cx)
    } else {
        update(a, |n| n.text = text);
        Ok(())
    }
}
fn attach(o: &JsObject, v: &JsValue, remove: bool, cx: &mut Context) -> JsResult<JsValue> {
    let a = node(v)?;
    if kind(&a) != 2 {
        return Err(invalid("Expected Attr"));
    }
    let bound = get(&a, |n| n.attr_owner.clone());
    if remove {
        if bound.as_ref() != Some(o) {
            return Err(event::exception("NotFoundError", cx)?);
        }
        change(o, node_name(&a), None, None, cx)?;
        return Ok(a.into());
    }
    if let Some(bound) = bound {
        if &bound == o {
            return Ok(a.into());
        }
        return Err(event::exception("InUseAttributeError", cx)?);
    }
    let name = node_name(&a);
    let old = position(o, &name.ns, name.local()).map(|i| {
        let (cached, text) = get(o, |n| (n.attrs[i].node.clone(), n.attrs[i].value.clone()));
        cached.unwrap_or_else(|| new_attr(owner(o), &name, text, cx))
    });
    let text = get(&a, |n| n.text.clone());
    change(o, name, Some(text), Some(a), cx)?;
    Ok(nullable(old))
}
pub(super) fn call(
    method: &str,
    o: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let create = method.starts_with("create");
    if kind(o) != if create { 9 } else { 1 } {
        return Err(invalid("Invalid attribute receiver"));
    }
    match method {
        "getAttributeNames" => {
            let keys = get(o, |n| {
                n.attrs
                    .iter()
                    .map(|e| JsValue::from(JsString::from(e.name.qualified.as_str())))
                    .collect::<Vec<_>>()
            });
            return Ok(JsArray::from_iter(keys, cx).into());
        }
        "hasAttributes" => return Ok(get(o, |n| !n.attrs.is_empty()).into()),
        "setNamedItem"
        | "setNamedItemNS"
        | "setAttributeNode"
        | "setAttributeNodeNS"
        | "removeAttributeNode" => {
            return attach(o, required(args, 0)?, method == "removeAttributeNode", cx);
        }
        _ => (),
    }
    let namespaced = method.ends_with("NS");
    let start = usize::from(namespaced);
    let first = required(args, 0)?;
    let ns = if namespaced && !first.is_null_or_undefined() {
        first.to_string(cx)?.to_std_string_lossy()
    } else {
        String::new()
    };
    let mut qualified = required(args, start)?.to_string(cx)?.to_std_string_lossy();
    let set = matches!(method, "setAttribute" | "setAttributeNS");
    let value = if set {
        Some(required(args, start + 1)?.to_string(cx)?)
    } else {
        None
    };
    let original = qualified.clone();
    if !namespaced && (if create { get(o, |n| !n.xml) } else { html(o) }) {
        qualified.make_ascii_lowercase();
    }
    let mut name = Name { ns, qualified };
    if create || set || method == "toggleAttribute" {
        name.validate(namespaced, cx)?;
    }
    if create {
        return Ok(new_attr(Some(o.clone()), &name, JsString::default(), cx).into());
    }
    // Namespace getters take a local name, while setters take a QName.
    let index = if namespaced {
        position(
            o,
            &name.ns,
            if set { name.local() } else { &name.qualified },
        )
    } else {
        by_name(o, &name.qualified, &original)
    };
    if let Some(i) = index {
        name = get(o, |n| n.attrs[i].name.clone());
    }
    match method {
        "getAttribute" | "getAttributeNS" => Ok(index
            .map(|i| get(o, |n| n.attrs[i].value.clone()).into())
            .unwrap_or_else(JsValue::null)),
        "hasAttribute" | "hasAttributeNS" => Ok(index.is_some().into()),
        "getNamedItem" | "getNamedItemNS" | "getAttributeNode" | "getAttributeNodeNS" => {
            Ok(nullable(index.map(|i| ensure(o, i, cx))))
        }
        "removeNamedItem" | "removeNamedItemNS" => {
            let Some(i) = index else {
                return Err(event::exception("NotFoundError", cx)?);
            };
            let a = ensure(o, i, cx);
            change(o, name, None, None, cx)?;
            Ok(a.into())
        }
        "toggleAttribute" => {
            let want = args
                .get(1)
                .filter(|v| !v.is_undefined())
                .map_or(index.is_none(), JsValue::to_boolean);
            if want != index.is_some() {
                change(o, name, want.then(JsString::default), None, cx)?;
            }
            Ok(want.into())
        }
        _ => {
            if set || index.is_some() {
                change(o, name, value, None, cx)?;
            }
            Ok(JsValue::undefined())
        }
    }
}

#[derive(Trace, Finalize, JsData)]
struct NamedNodeMap(JsObject);
fn element_of(t: &JsObject) -> JsObject {
    t.downcast_ref::<NamedNodeMap>().unwrap().0.clone()
}
fn supported(o: &JsObject) -> Vec<JsString> {
    let lower = html(o);
    get(o, |n| {
        let mut seen = HashSet::new();
        n.attrs
            .iter()
            .map(|e| e.name.qualified.as_str())
            .filter(|q| (!lower || !q.bytes().any(|b| b.is_ascii_uppercase())) && seen.insert(*q))
            .map(JsString::from)
            .collect()
    })
}
impl indexed::Indexed for NamedNodeMap {
    fn index(t: &JsObject, i: usize, cx: &mut Context) -> Option<JsValue> {
        let o = element_of(t);
        get(&o, |n| i < n.attrs.len()).then(|| ensure(&o, i, cx).into())
    }
    fn keys(t: &JsObject) -> (usize, Vec<JsString>) {
        let o = element_of(t);
        (get(&o, |n| n.attrs.len()), supported(&o))
    }
    fn named(t: &JsObject, key: &JsString, cx: &mut Context) -> Option<JsObject> {
        let o = element_of(t);
        let q = key.to_std_string().ok()?;
        if html(&o) && q.bytes().any(|b| b.is_ascii_uppercase()) {
            return None;
        }
        by_name(&o, &q, &q).map(|i| ensure(&o, i, cx))
    }
}
impl Class for NamedNodeMap {
    const NAME: &'static str = "NamedNodeMap";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (method, len) in [
            ("item", 1),
            ("getNamedItem", 1),
            ("getNamedItemNS", 2),
            ("setNamedItem", 1),
            ("setNamedItemNS", 1),
            ("removeNamedItem", 1),
            ("removeNamedItemNS", 2),
        ] {
            class.method(
                JsString::from(method),
                len,
                NativeFunction::from_copy_closure(move |v, args, cx| {
                    let t = indexed::target::<Self>(v, cx)?;
                    if method == "item" {
                        let i = required(args, 0)?.to_u32(cx)? as usize;
                        return Ok(<Self as indexed::Indexed>::index(&t, i, cx)
                            .unwrap_or_else(JsValue::null));
                    }
                    call(method, &element_of(&t), args, cx)
                }),
            );
        }
        let len = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|v, _, cx| {
                let o = element_of(&indexed::target::<Self>(v, cx)?);
                Ok(get(&o, |n| n.attrs.len()).into())
            }),
        )
        .build();
        class
            .accessor(js_string!("length"), Some(len), None, ACCESS)
            .property(
                boa_engine::JsSymbol::to_string_tag(),
                js_string!("NamedNodeMap"),
                Attribute::CONFIGURABLE,
            );
        Ok(())
    }
}
pub(super) fn map(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) != 1 {
        return Err(invalid("Expected Element"));
    }
    if let Some(list) = get(o, |n| n.attr_map.clone()) {
        return Ok(list.into());
    }
    let target = NamedNodeMap::from_data(NamedNodeMap(o.clone()), cx)?;
    let list = indexed::wrap::<NamedNodeMap>(target, cx)?;
    update(o, |n| n.attr_map = Some(list.clone()));
    Ok(list.into())
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<NamedNodeMap>()?;
    let proto = cx.get_global_class::<NamedNodeMap>().unwrap().prototype();
    let array = cx.intrinsics().constructors().array().prototype();
    let iterator = boa_engine::JsSymbol::iterator();
    proto.define_property_or_throw(
        iterator.clone(),
        PropertyDescriptor::builder()
            .value(array.get(iterator, cx)?)
            .writable(true)
            .configurable(true),
        cx,
    )?;
    tokens::install(cx)
}

#[test]
#[ignore = "requires upstream/compare-attributes.sh"]
fn blink_attributes() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let doc = document(&mut realm.cx).build();
    let o = element("p", Some(doc.clone()), &mut realm.cx);
    let names = ["a", "A", "p:id", "P:id", "p:Id", "é", "item", "0"];
    let data =
        std::fs::read_to_string(std::env::var_os("BLINK_ATTRIBUTE_VECTORS").unwrap()).unwrap();
    let mut lines = data.lines();
    for mask in 0..16384usize {
        update(&doc, |n| n.xml = mask & 2 == 0);
        update(&o, |n| {
            n.namespace = (mask & 1 != 0).then_some(js_string!("http://www.w3.org/1999/xhtml"));
            n.attrs.clear();
        });
        for i in 0..4 {
            let key = names[(mask >> (2 + 3 * i)) & 7];
            let ns = if i == 1 && key == "p:id" {
                String::new()
            } else {
                i.to_string()
            };
            parsed(&o, ns, key.into(), JsString::default());
        }
        let expected: Vec<_> = lines.by_ref().take_while(|s| !s.is_empty()).collect();
        let got = supported(&o);
        assert_eq!(
            got,
            expected
                .iter()
                .map(|s| JsString::from(*s))
                .collect::<Vec<_>>(),
            "mask {mask}"
        );
        let membership: String = names
            .iter()
            .map(|q| {
                if got.contains(&JsString::from(*q)) {
                    '1'
                } else {
                    '0'
                }
            })
            .collect();
        assert_eq!(membership, lines.next().unwrap(), "mask {mask}");
        let found: String = names
            .iter()
            .map(|q| {
                let hint = if html(&o) {
                    q.to_ascii_lowercase()
                } else {
                    q.to_string()
                };
                by_name(&o, &hint, q).map_or('0', |i| char::from(b'1' + i as u8))
            })
            .collect();
        assert_eq!(found, lines.next().unwrap(), "mask {mask}");
    }
    assert!(lines.next().is_none());
}
