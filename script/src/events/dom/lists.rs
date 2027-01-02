// ChildNodeList and HTMLCollection expose live indexed properties. A
// querySelectorAll NodeList instead owns a snapshot of the matched nodes.
use super::*;
use boa_engine::{JsSymbol, object::builtins::JsProxy, property::PropertyKey};
use indexed::Indexed;
use std::collections::HashSet;

#[derive(Trace, Finalize, JsData)]
enum Source {
    Children(JsObject, bool),
    Tags {
        root: JsObject,
        original: JsString,
        lower: JsString,
    },
    Namespace(JsObject, Option<JsString>, JsString),
    Classes(JsObject, Vec<JsString>, bool),
    Window(JsObject, JsString),
    Static(Vec<JsObject>),
    Options(JsObject, bool),
    SelectIndices(JsObject),
    Controls(JsObject),
}
impl Source {
    fn items(&self) -> Vec<JsObject> {
        match self {
            Self::Children(o, elements) => children(o)
                .into_iter()
                .filter(|n| !*elements || kind(n) == 1)
                .collect(),
            Self::Tags {
                root,
                original,
                lower,
            } => descendants(root)
                .filter(|node| {
                    get(node, |n| {
                        n.kind == 1
                            && (original == "*"
                                || &n.qualified_name()
                                    == if n.html()
                                        && !n.owner.as_ref().is_some_and(|doc| get(doc, |d| d.xml))
                                    {
                                        lower
                                    } else {
                                        original
                                    })
                    })
                })
                .collect(),
            Self::Namespace(root, ns, local) => descendants(root)
                .filter(|node| {
                    get(node, |n| {
                        n.kind == 1
                            && (local == "*" || n.local_name() == *local)
                            && (ns.as_ref().is_some_and(|s| s == "*") || *ns == n.namespace)
                    })
                })
                .collect(),
            Self::Classes(_, names, _) if names.is_empty() => vec![],
            Self::Classes(root, names, quirks) => descendants(root)
                .filter(|node| {
                    kind(node) == 1
                        && attr(node, "class").is_some_and(|raw| {
                            let classes = tokens::split(&raw, *quirks);
                            names.iter().all(|name| classes.contains(name))
                        })
                })
                .collect(),
            Self::Window(doc, name) => descendants(doc).filter(|n| matches_name(n, name)).collect(),
            Self::Options(o, selected) => select::items(o)
                .into_iter()
                .filter(|v| !*selected || get(v, |n| n.selected))
                .collect(),
            Self::SelectIndices(o) => select::items(o),
            Self::Controls(o) => validity::controls(o),
            Self::Static(items) => items.clone(),
        }
    }
    fn collection(&self) -> bool {
        !matches!(self, Self::Static(_) | Self::Children(_, false))
    }
    fn len(&self) -> usize {
        match self {
            Self::Static(items) => items.len(),
            Self::Children(o, false) => get(o, |n| n.children.len()),
            _ => self.items().len(),
        }
    }
    fn wrap(self, cx: &mut Context) -> JsResult<JsObject> {
        let proto = &cx.get_data::<State>().unwrap().prototypes;
        let proto = if matches!(self, Self::Options(_, false)) {
            &proto.options
        } else if matches!(self, Self::SelectIndices(_)) {
            &proto.select
        } else if self.collection() {
            &proto.html_collection
        } else {
            &proto.node_list
        }
        .clone();
        let target = ObjectInitializer::with_native_data_and_proto(self, proto, cx).build();
        indexed::wrap::<Self>(target, cx)
    }
}

// Blink's UpdateIdNameCache keeps separate id and name lists. For a single
// lookup, save just the first matching name and keep looking for an id.
fn find_name(
    entries: impl Iterator<Item = (Option<JsString>, Option<JsString>)>,
    key: &JsString,
) -> Option<usize> {
    if key.is_empty() {
        return None;
    }
    let mut fallback = None;
    for (i, (id, name)) in entries.enumerate() {
        if id.as_ref() == Some(key) {
            return Some(i);
        }
        if fallback.is_none() && name.as_ref() == Some(key) {
            fallback = Some(i);
        }
    }
    fallback
}

fn supported(entries: impl Iterator<Item = (Option<JsString>, Option<JsString>)>) -> Vec<JsString> {
    let mut seen = HashSet::new();
    entries
        .flat_map(|(id, name)| [id, name])
        .flatten()
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect()
}

fn attributes(node: &JsObject) -> (Option<JsString>, Option<JsString>) {
    (
        attr(node, "id"),
        if get(node, Node::html) {
            attr(node, "name")
        } else {
            None
        },
    )
}

// Numeric access on native DOM nodes delegates to this object. The node
// remains the EventTarget and the identity stored in the parent/child tree.
pub(super) fn select_indices(o: &JsObject, cx: &mut Context) {
    let indices = Source::SelectIndices(o.clone())
        .wrap(cx)
        .expect("select index backing");
    o.set_prototype(Some(indices));
}
pub(super) fn controls(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if let Some(list) = get(o, |n| n.lists[4].clone()) {
        return Ok(list.into());
    }
    let list = Source::Controls(o.clone()).wrap(cx)?;
    update(o, |n| n.lists[4] = Some(list.clone()));
    Ok(list.into())
}
pub(super) fn options(o: &JsObject, selected: bool, cx: &mut Context) -> JsResult<JsValue> {
    let slot = 2 + usize::from(selected);
    if let Some(list) = get(o, |n| n.lists[slot].clone()) {
        return Ok(list.into());
    }
    let list = Source::Options(o.clone(), selected).wrap(cx)?;
    update(o, |n| n.lists[slot] = Some(list.clone()));
    Ok(list.into())
}
pub(super) fn options_owner(v: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    let target = indexed::target::<Source>(v, cx)?;
    match &*target.downcast_ref::<Source>().unwrap() {
        Source::Options(o, false) => Ok(o.clone()),
        _ => Err(invalid("Expected HTMLOptionsCollection")),
    }
}
pub(super) fn named_option(o: &JsObject, key: &JsString) -> Option<JsObject> {
    let items = select::items(o);
    find_name(items.iter().map(attributes), key).map(|i| items[i].clone())
}
impl Indexed for Source {
    fn writable_index(t: &JsObject) -> bool {
        matches!(
            *t.downcast_ref::<Source>().unwrap(),
            Self::Options(_, false) | Self::SelectIndices(_)
        )
    }
    fn put(t: &JsObject, i: usize, value: &JsValue, cx: &mut Context) -> JsResult<bool> {
        let o = match &*t.downcast_ref::<Source>().unwrap() {
            Self::Options(o, false) | Self::SelectIndices(o) => o.clone(),
            _ => return Ok(false),
        };
        select::set_item(&o, i, value, cx)?;
        Ok(true)
    }
    fn index(target: &JsObject, i: usize, _: &mut Context) -> Option<JsValue> {
        let source = target.downcast_ref::<Self>().unwrap();
        let value = match &*source {
            Self::Static(items) => items.get(i).cloned(),
            Self::Children(o, false) => get(o, |n| n.children.get(i).cloned()),
            _ => source.items().get(i).cloned(),
        };
        value.map(Into::into)
    }
    fn keys(target: &JsObject) -> (usize, Vec<JsString>) {
        let source = target.downcast_ref::<Self>().unwrap();
        if !source.collection() || matches!(*source, Self::SelectIndices(_)) {
            return (source.len(), vec![]);
        }
        let items = source.items();
        (items.len(), supported(items.iter().map(attributes)))
    }
    fn named(target: &JsObject, key: &JsString, _: &mut Context) -> Option<JsObject> {
        let source = target.downcast_ref::<Self>().unwrap();
        if !source.collection() || key.is_empty() || matches!(*source, Self::SelectIndices(_)) {
            return None;
        }
        let items = source.items();
        let i = find_name(items.iter().map(attributes), key)?;
        Some(items[i].clone())
    }
}
pub(super) fn live(o: &JsObject, elements: bool, cx: &mut Context) -> JsResult<JsValue> {
    let slot = usize::from(elements);
    if let Some(cached) = get(o, |n| n.lists[slot].clone()) {
        return Ok(cached.into());
    }
    let value = Source::Children(o.clone(), elements).wrap(cx)?;
    update(o, |n| n.lists[slot] = Some(value.clone()));
    Ok(value.into())
}
// ClassCollection captures the document mode at creation. The descendants
// and their attributes remain live, including on disconnected subtrees.
pub(super) fn by_class(root: &JsObject, raw: JsString, cx: &mut Context) -> JsResult<JsValue> {
    let quirks = owner(root).is_some_and(|doc| get(&doc, |n| n.quirks));
    Source::Classes(root.clone(), tokens::split(&raw, quirks), quirks)
        .wrap(cx)
        .map(Into::into)
}
pub(super) fn tags(o: &JsObject, q: String, cx: &mut Context) -> JsResult<JsValue> {
    Ok(Source::Tags {
        root: o.clone(),
        lower: JsString::from(q.to_ascii_lowercase()),
        original: JsString::from(q),
    }
    .wrap(cx)?
    .into())
}
pub(super) fn snapshot(items: Vec<JsObject>, cx: &mut Context) -> JsResult<JsValue> {
    Ok(Source::Static(items).wrap(cx)?.into())
}
pub(super) fn by_namespace(
    root: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    required(args, 1)?;
    let ns = if args[0].is_null_or_undefined() {
        None
    } else {
        Some(args[0].to_string(cx)?).filter(|s| !s.is_empty())
    };
    Source::Namespace(root.clone(), ns, args[1].to_string(cx)?)
        .wrap(cx)
        .map(Into::into)
}

fn receiver(this: &JsValue, collection: bool, cx: &mut Context) -> JsResult<JsObject> {
    let target = indexed::target::<Source>(this, cx)?;
    if target.downcast_ref::<Source>().unwrap().collection() != collection {
        return Err(invalid("Incorrect list receiver"));
    }
    Ok(target)
}

fn named(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let target = receiver(this, true, cx)?;
    let key = required(args, 0)?.to_string(cx)?;
    Ok(Source::named(&target, &key, cx)
        .map(Into::into)
        .unwrap_or_else(JsValue::null))
}

pub(super) fn install(cx: &mut Context) -> JsResult<(JsObject, JsObject)> {
    let base = cx.intrinsics().constructors().object().prototype();
    let node_list = prototype("NodeList", 255, &base, cx)?;
    let html_collection = prototype("HTMLCollection", 255, &base, cx)?;
    let array = cx.intrinsics().constructors().array().prototype();
    for (proto, collection) in [(&node_list, false), (&html_collection, true)] {
        let len = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, _, cx| {
                let target = receiver(this, collection, cx)?;
                let len = target.downcast_ref::<Source>().unwrap().len();
                Ok(len.into())
            }),
        )
        .name(js_string!("get length"))
        .build();
        proto.define_property_or_throw(
            js_string!("length"),
            PropertyDescriptor::builder()
                .get(len)
                .configurable(true)
                .enumerable(true),
            cx,
        )?;
        let item = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                let target = receiver(this, collection, cx)?;
                let i = required(args, 0)?.to_u32(cx)? as usize;
                Ok(Source::index(&target, i, cx).unwrap_or_else(JsValue::null))
            }),
        )
        .name(js_string!("item"))
        .length(1)
        .build();
        proto.create_data_property_or_throw(js_string!("item"), item, cx)?;
        proto.define_property_or_throw(
            JsSymbol::iterator(),
            PropertyDescriptor::builder()
                .value(array.get(JsSymbol::iterator(), cx)?)
                .writable(true)
                .configurable(true),
            cx,
        )?;
    }
    let f = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(named))
        .name(js_string!("namedItem"))
        .length(1)
        .build();
    html_collection.create_data_property_or_throw(js_string!("namedItem"), f, cx)?;
    for key in ["keys", "values", "entries", "forEach"] {
        node_list.create_data_property_or_throw(
            JsString::from(key),
            array.get(JsString::from(key), cx)?,
            cx,
        )?;
    }
    Ok((node_list, html_collection))
}
// WindowProperties::AnonymousNamedGetter and WindowNameCollection.
// Install only on Window's chain. Elements share an event handler prototype,
// and must never inherit named access to the surrounding document.
struct NamedWindow {
    document: JsObject,
    reflect_get: JsObject,
}
fn matches_name(node: &JsObject, name: &JsString) -> bool {
    kind(node) == 1
        && (attr(node, "id").as_ref() == Some(name)
            || (get(node, |n| {
                matches!(
                    n.name.to_std_string_lossy().as_str(),
                    "FORM" | "IMG" | "EMBED" | "OBJECT"
                )
            }) && attr(node, "name").as_ref() == Some(name)))
}
pub(super) fn window_names(doc: &JsObject, cx: &mut Context) -> JsResult<()> {
    let global = cx.global_object();
    let reflect_get = global
        .get(js_string!("Reflect"), cx)?
        .as_object()
        .unwrap()
        .get(js_string!("get"), cx)?
        .as_callable()
        .unwrap();
    cx.insert_data(NamedWindow {
        document: doc.clone(),
        reflect_get,
    });
    let target = JsObject::with_object_proto(cx.intrinsics());
    target.set_prototype(global.prototype());
    let names = JsProxy::builder(target)
        .has(|_, a, cx| {
            let key = a[1].to_property_key(cx)?;
            if a[0].as_object().unwrap().has_property(key.clone(), cx)? {
                return Ok(true.into());
            }
            let PropertyKey::String(name) = key else {
                return Ok(false.into());
            };
            let doc = &cx.get_data::<NamedWindow>().unwrap().document;
            Ok((!name.is_empty() && descendants(doc).any(|n| matches_name(&n, &name))).into())
        })
        .get(|_, a, cx| {
            let key = a[1].to_property_key(cx)?;
            if let PropertyKey::String(ref name) = key
                && !name.is_empty()
                && !a[0].as_object().unwrap().has_property(key.clone(), cx)?
            {
                let doc = cx.get_data::<NamedWindow>().unwrap().document.clone();
                let mut nodes = descendants(&doc).filter(|n| matches_name(n, name));
                let Some(first) = nodes.next() else {
                    return Ok(JsValue::undefined());
                };
                if nodes.next().is_some() {
                    return Ok(Source::Window(doc.clone(), name.clone()).wrap(cx)?.into());
                }
                return Ok(first.into());
            }
            let get = cx.get_data::<NamedWindow>().unwrap().reflect_get.clone();
            get.call(&JsValue::undefined(), a, cx)
        })
        .build(cx)?;
    global.set_prototype(Some(names.into()));
    Ok(())
}

#[test]
#[ignore = "requires upstream/compare-collections.sh"]
fn blink_collections() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let nodes: [JsObject; 3] = std::array::from_fn(|_| element("p", None, &mut realm.cx));
    let keys = ["", "a", "b", "c"].map(JsString::from);
    let bytes = std::fs::read(std::env::var_os("BLINK_COLLECTION_VECTORS").unwrap()).unwrap();
    let mut data = bytes.into_iter();
    for mask in 0..32768usize {
        let mut bits = mask;
        for node in &nodes {
            update(node, |n| {
                n.namespace =
                    (bits & 16 != 0).then_some(js_string!("http://www.w3.org/1999/xhtml"));
                n.attrs = vec![
                    attributes::Entry::plain("id".into(), keys[bits & 3].clone()),
                    attributes::Entry::plain("name".into(), keys[(bits >> 2) & 3].clone()),
                ];
            });
            bits >>= 5;
        }
        for key in &keys {
            let found = find_name(nodes.iter().map(attributes), key);
            assert_eq!(
                found.map_or(0, |i| i as u8 + 1),
                data.next().unwrap(),
                "mask {mask}, key {key:?}"
            );
        }
        for name in supported(nodes.iter().map(attributes)) {
            assert_eq!(
                name.to_std_string_lossy().as_bytes(),
                &[data.next().unwrap()],
                "mask {mask}"
            );
        }
        assert_eq!(data.next(), Some(0), "mask {mask}");
    }
    assert!(data.next().is_none());
}
