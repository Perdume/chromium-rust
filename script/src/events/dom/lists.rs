// ChildNodeList and HTMLCollection expose live indexed properties. A
// querySelectorAll NodeList instead owns a snapshot of the matched nodes.
use super::*;
use boa_engine::{JsSymbol, object::builtins::JsProxy, property::PropertyKey};

#[derive(Trace, Finalize, JsData)]
enum Source {
    Children(JsObject, bool),
    Tags(JsObject, String),
    Classes(JsObject, Vec<JsString>, bool),
    Window(JsObject, JsString),
    Static(Vec<JsObject>),
}
impl Source {
    fn items(&self) -> Vec<JsObject> {
        match self {
            Self::Children(o, elements) => children(o)
                .into_iter()
                .filter(|n| !*elements || kind(n) == 1)
                .collect(),
            Self::Tags(o, q) => descendants(o)
                .filter(|n| {
                    kind(n) == 1
                        && (q == "*"
                            || get(n, |v| v.name.to_std_string_lossy().eq_ignore_ascii_case(q)))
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
            Self::Static(items) => items.clone(),
        }
    }
    fn wrap(self, cx: &mut Context) -> JsResult<JsObject> {
        let proto = &cx.get_data::<State>().unwrap().prototypes;
        let proto = match self {
            Self::Children(_, true) | Self::Tags(..) | Self::Classes(..) | Self::Window(..) => {
                &proto.html_collection
            }
            _ => &proto.node_list,
        }
        .clone();
        let target = ObjectInitializer::with_native_data_and_proto(self, proto, cx).build();
        Ok(JsProxy::builder(target)
            .get(|_, args, cx| {
                let o = args[0].as_object().unwrap();
                let key = args[1].to_property_key(cx)?;
                if o.has_own_property(key.clone(),cx)? {
                    return o.get(key,cx);
                }
                match key {
                    PropertyKey::Index(i) => Ok(o
                        .downcast_ref::<Source>()
                        .unwrap()
                        .items()
                        .get(i.get() as usize)
                        .cloned()
                        .map(Into::into)
                        .unwrap_or_else(JsValue::undefined)),
                    PropertyKey::String(ref s) if s == "length" => {
                        Ok(o.downcast_ref::<Source>().unwrap().items().len().into())
                    }
                    _ => o.get(key, cx),
                }
            })
            .get_own_property_descriptor(|_, args, cx| {
                let o = args[0].as_object().unwrap();
                if let PropertyKey::Index(i) = args[1].to_property_key(cx)? {
                    let item = o
                        .downcast_ref::<Source>()
                        .unwrap()
                        .items()
                        .get(i.get() as usize)
                        .cloned();
                    if let Some(value) = item {
                        return Ok(ObjectInitializer::new(cx)
                            .property(js_string!("value"), value, Attribute::all())
                            .property(js_string!("writable"), false, Attribute::all())
                            .property(js_string!("enumerable"), true, Attribute::all())
                            .property(js_string!("configurable"), true, Attribute::all())
                            .build()
                            .into());
                    }
                }
                boa_engine::builtins::object::OrdinaryObject::get_own_property_descriptor(&JsValue::undefined(),args,cx)
            })
            .own_keys(|_, args, cx| {
                let o = args[0].as_object().unwrap();
                let len = o.downcast_ref::<Source>().unwrap().items().len();
                Ok(boa_engine::object::builtins::JsArray::from_iter(
                    (0..len).map(|i| JsValue::from(JsString::from(i.to_string()))).chain(o.own_property_keys(cx)?.into_iter().filter(|key| !matches!(key,PropertyKey::Index(i) if (i.get() as usize)<len)).map(JsValue::from)),
                    cx,
                )
                .into())
            })
            .has(|_, args, cx| {
                let o = args[0].as_object().unwrap();
                let key = args[1].to_property_key(cx)?;
                match key {
                    PropertyKey::Index(i) => Ok(((i.get() as usize)
                        < o.downcast_ref::<Source>().unwrap().items().len())
                    .into()),
                    PropertyKey::String(ref s) if s == "length" => Ok(true.into()),
                    _ => o.has_property(key, cx).map(Into::into),
                }
            })
            .build(cx)?
            .into())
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
    Ok(Source::Tags(o.clone(), q).wrap(cx)?.into())
}
pub(super) fn snapshot(items: Vec<JsObject>, cx: &mut Context) -> JsResult<JsValue> {
    Ok(Source::Static(items).wrap(cx)?.into())
}
fn item(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let idx = required(args, 0)?.to_u32(cx)?;
    let value = this.to_object(cx)?.get(idx, cx)?;
    Ok(if value.is_undefined() {
        JsValue::null()
    } else {
        value
    })
}
fn named(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let key = required(args, 0)?.to_string(cx)?;
    if key.is_empty() {
        return Ok(JsValue::null());
    }
    let list = this.to_object(cx)?;
    let len = list.get(js_string!("length"), cx)?.to_u32(cx)?;
    for i in 0..len {
        let child = node(&list.get(i, cx)?)?;
        if ["id", "name"]
            .iter()
            .any(|k| attr(&child, k).as_ref() == Some(&key))
        {
            return Ok(child.into());
        }
    }
    Ok(JsValue::null())
}
pub(super) fn install(cx: &mut Context) -> JsResult<(JsObject, JsObject)> {
    let base = cx.intrinsics().constructors().object().prototype();
    let node_list = prototype("NodeList", 255, &base, cx)?;
    let html_collection = prototype("HTMLCollection", 255, &base, cx)?;
    let array = cx.intrinsics().constructors().array().prototype();
    for proto in [&node_list, &html_collection] {
        let f = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(item))
            .length(1)
            .build();
        proto.create_data_property_or_throw(js_string!("item"), f, cx)?;
        proto.create_data_property_or_throw(
            JsSymbol::iterator(),
            array.get(JsSymbol::iterator(), cx)?,
            cx,
        )?;
    }
    let f = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(named))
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
