// FontFaceSetDocument. The CSS-connected prefix survives clear() and delete().
// A pending ready promise belongs to the whole loading cycle.
use super::*;
use crate::pair_iterable::PairIterable;

#[derive(PartialEq)]
struct Source {
    node: JsObject,
    base: Option<url::Url>,
    text: JsString,
}

pub(super) struct Registry {
    pub doc: JsObject,
    set: JsObject,
    sheets: Vec<(Source, Vec<JsObject>)>,
    external: std::collections::HashMap<String, (url::Url, JsString)>,
}
pub(super) fn registry(cx: &Context) -> &Registry {
    cx.get_data::<Registry>().unwrap()
}
#[derive(JsData, Trace, Finalize)]
pub(in crate::events) struct Set {
    pub data: JsObject,
    pub items: Vec<JsObject>,
    linked: usize,
    pending: Vec<JsObject>,
    ready: JsPromise,
    callbacks: Option<ResolvingFunctions>,
    success: Vec<JsObject>,
    failed: Vec<JsObject>,
    queued: bool,
}
pub(crate) fn install(doc: &JsObject, cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Face>()?;
    crate::pair_iterable::register::<Set>(cx)?;
    let class = cx.get_global_class::<Set>().unwrap();
    let base = cx.get_global_class::<Target>().unwrap();
    class.constructor().set_prototype(Some(base.constructor()));
    let proto = class.prototype();
    proto.set_prototype(Some(base.prototype()));
    for name in ["loading", "loadingdone", "loadingerror"] {
        handler(&proto, name, cx)?;
    }
    let (ready, callbacks) = JsPromise::new_pending(cx);
    let set = Set::from_data(
        Set {
            data: Target::from_data(Target::default(), cx)?,
            items: vec![],
            linked: 0,
            pending: vec![],
            ready,
            callbacks: None,
            success: vec![],
            failed: vec![],
            queued: false,
        },
        cx,
    )?;
    callbacks
        .resolve
        .call(&JsValue::undefined(), &[set.clone().into()], cx)?;
    cx.insert_data(Registry {
        doc: doc.clone(),
        set,
        sheets: vec![],
        external: Default::default(),
    });
    let getter = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(|this, _, cx| {
            if this.as_object().as_ref() != Some(&registry(cx).doc) {
                return Err(invalid("Expected document"));
            }
            Ok(refresh(cx)?.into())
        }),
    )
    .build();
    doc.define_property_or_throw(
        js_string!("fonts"),
        PropertyDescriptor::builder()
            .get(getter)
            .configurable(true)
            .enumerable(true),
        cx,
    )?;
    Ok(())
}
// Only the host supplies these entries. The CSS URL after redirects
// resolves relative font sources, independently of the HTML base element.
pub(super) fn external(sheets: &serde_json::Map<String, serde_json::Value>, cx: &mut Context) {
    let reg = cx.host_defined_mut().get_mut::<Registry>().unwrap();
    reg.external = sheets
        .iter()
        .filter_map(|(key, value)| {
            let base = url::Url::parse(value[0].as_str()?).ok()?;
            Some((key.clone(), (base, JsString::from(value[1].as_str()?))))
        })
        .collect();
}

fn stylesheet(
    node: JsObject,
    reg: &Registry,
    base: Option<&url::Url>,
    screen: blink_media::Media,
) -> Option<Source> {
    let link = get(&node, |n| match n.kind {
        1 if n.name == "STYLE" => Some(false),
        1 if n.name == "LINK" => Some(true),
        _ => None,
    })?;
    if attr(&node, "disabled").is_some()
        || attr(&node, "type").is_some_and(|v| {
            !v.is_empty() && !v.to_std_string_lossy().eq_ignore_ascii_case("text/css")
        })
        || attr(&node, "media")
            .is_some_and(|v| !v.is_empty() && !screen.matches(&v.to_std_string_lossy()))
    {
        return None;
    }
    if !link {
        return Some(Source {
            text: scripts::text(&node),
            node,
            base: base.cloned(),
        });
    }
    let relation = attr(&node, "rel")?.to_std_string_lossy();
    let has = |token: &str| {
        relation
            .split_ascii_whitespace()
            .any(|v| v.eq_ignore_ascii_case(token))
    };
    if !has("stylesheet") || has("alternate") {
        return None;
    }
    let href = attr(&node, "href")?.to_std_string_lossy();
    let request = base?.join(&href).ok()?;
    let (resolved, text) = reg.external.get(request.as_str())?;
    Some(Source {
        node,
        text: text.clone(),
        base: Some(resolved.clone()),
    })
}

pub(super) fn refresh(cx: &mut Context) -> JsResult<JsObject> {
    let reg = registry(cx);
    let doc = reg.doc.clone();
    let set = reg.set.clone();
    let base = url::Url::parse(&scripts::base_uri(&doc, cx)).ok();
    let screen = crate::media::screen(cx);
    let styles: Vec<_> = descendants(&doc)
        .filter_map(|o| stylesheet(o, reg, base.as_ref(), screen))
        .collect();
    if styles
        .iter()
        .eq(reg.sheets.iter().map(|(source, _)| source))
    {
        return Ok(set);
    }
    // FontFaceCache keeps existing faces and loading state for an
    // unchanged rule when another sheet is inserted or removed.
    let mut sheets = vec![];
    let mut linked = vec![];
    for source in styles {
        let faces =
            if let Some((_, faces)) = registry(cx).sheets.iter().find(|(old, _)| *old == source) {
                faces.clone()
            } else {
                css::rules(&source.text.to_std_string_lossy(), source.base.as_ref())
                    .into_iter()
                    .map(|f| Face::from_data(f, cx))
                    .collect::<JsResult<Vec<_>>>()?
            };
        linked.extend(faces.iter().cloned());
        sheets.push((source, faces));
    }
    cx.host_defined_mut().get_mut::<Registry>().unwrap().sheets = sheets;
    {
        let mut s = set.downcast_mut::<Set>().unwrap();
        let old = s.linked;
        s.linked = linked.len();
        s.items.splice(..old, linked);
    }
    prune(&set, cx);
    Ok(set)
}
fn fire(set: &JsObject, name: &str, faces: &[JsObject], cx: &mut Context) -> JsResult<()> {
    let event = payload::font_event(name, faces, cx)?;
    dispatch(set, set, &event, true, cx)?;
    Ok(())
}
pub(super) fn observe(face: &JsObject, cx: &mut Context) -> JsResult<()> {
    let set = registry(cx).set.clone();
    let mut s = set.downcast_mut::<Set>().unwrap();
    if !s.items.contains(face)
        || s.pending.contains(face)
        || !face.downcast_ref::<Face>().unwrap().loading
    {
        return Ok(());
    }
    s.pending.push(face.clone());
    if s.callbacks.is_none() {
        let (p, callbacks) = JsPromise::new_pending(cx);
        s.ready = p;
        s.callbacks = Some(callbacks);
        drop(s);
        crate::timers::queue_task(cx, move |cx| {
            fire(&set, "loading", &[], cx)?;
            Ok(JsValue::undefined())
        });
    }
    Ok(())
}
fn done(set: &JsObject, cx: &mut Context) {
    let mut s = set.downcast_mut::<Set>().unwrap();
    if !s.pending.is_empty() || s.callbacks.is_none() || s.queued {
        return;
    }
    s.queued = true;
    let set = set.clone();
    crate::timers::queue_task(cx, move |cx| {
        let (ok, errors, callbacks) = {
            let mut s = set.downcast_mut::<Set>().unwrap();
            s.queued = false;
            if !s.pending.is_empty() {
                return Ok(JsValue::undefined());
            }
            (
                std::mem::take(&mut s.success),
                std::mem::take(&mut s.failed),
                s.callbacks.take(),
            )
        };
        fire(&set, "loadingdone", &ok, cx)?;
        if !errors.is_empty() {
            fire(&set, "loadingerror", &errors, cx)?;
        }
        if let Some(cb) = callbacks {
            cb.resolve
                .call(&JsValue::undefined(), &[set.clone().into()], cx)?;
        }
        Ok(JsValue::undefined())
    })
}
fn prune(set: &JsObject, cx: &mut Context) {
    let mut s = set.downcast_mut::<Set>().unwrap();
    let items = s.items.clone();
    s.pending.retain(|f| items.contains(f));
    drop(s);
    done(set, cx)
}
pub(super) fn completed(face: &JsObject, cx: &mut Context) -> JsResult<()> {
    let set = registry(cx).set.clone();
    let mut s = set.downcast_mut::<Set>().unwrap();
    if let Some(i) = s.pending.iter().position(|f| f == face) {
        s.pending.remove(i);
        if face.downcast_ref::<Face>().unwrap().file.is_some() {
            s.success.push(face.clone())
        } else {
            s.failed.push(face.clone())
        }
    }
    drop(s);
    done(&set, cx);
    Ok(())
}
fn object(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Set>())
        .ok_or_else(|| invalid("Expected FontFaceSet"))
}
impl PairIterable for Set {
    const ITERATOR: &'static str = "values";
    fn at(&self, index: usize) -> Option<(JsValue, JsValue)> {
        self.items
            .get(index)
            .map(|o| (o.clone().into(), o.clone().into()))
    }
}
fn invoke(name: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let set = object(this)?;
    refresh(cx)?;
    match name {
        "add" | "has" | "delete" => {
            let obj = face(required(args, 0)?)?;
            let mut s = set.downcast_mut::<Set>().unwrap();
            let index = s.items.iter().position(|o| *o == obj);
            match name {
                "has" => Ok(index.is_some().into()),
                "delete" => {
                    let Some(i) = index.filter(|i| *i >= s.linked) else {
                        return Ok(false.into());
                    };
                    s.items.remove(i);
                    drop(s);
                    prune(&set, cx);
                    Ok(true.into())
                }
                _ => {
                    if index.is_none() {
                        s.items.push(obj.clone());
                    }
                    drop(s);
                    observe(&obj, cx)?;
                    Ok(this.clone())
                }
            }
        }
        "clear" => {
            let mut s = set.downcast_mut::<Set>().unwrap();
            let linked = s.linked;
            s.items.truncate(linked);
            drop(s);
            prune(&set, cx);
            Ok(JsValue::undefined())
        }
        "check" | "load" => {
            let style = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
            let text = if args.get_or_undefined(1).is_undefined() {
                " ".into()
            } else {
                args[1].to_string(cx)?.to_std_string_lossy()
            };
            let Some(query) = canvas::text::style::query(&style) else {
                return Err(event::exception("SyntaxError", cx)?);
            };
            // Converting either argument can replace a stylesheet.
            refresh(cx)?;
            let faces = matches(&set, &query, &text);
            if name == "check" {
                return Ok(faces
                    .iter()
                    .all(|o| o.downcast_ref::<Face>().unwrap().file.is_some())
                    .into());
            }
            let mut promises = vec![];
            for f in faces {
                start(&f, cx)?;
                promises.push(loaded(&f, cx)?);
            }
            Ok(JsPromise::all(promises, cx)?.into())
        }
        _ => Set::iterate(name, set, this, args, cx),
    }
}
impl Class for Set {
    const NAME: &'static str = "FontFaceSet";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        for k in ["ready", "size", "status"] {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, cx| {
                    let set = object(this)?;
                    refresh(cx)?;
                    // Canvas and load() start only matching faces. The worker
                    // has no layout tree, so ready waits for all inline faces.
                    // has(), check(), iteration and size never start a load.
                    if k == "ready" {
                        let linked = {
                            let s = set.downcast_ref::<Set>().unwrap();
                            s.items[..s.linked].to_vec()
                        };
                        for face in linked {
                            start(&face, cx)?;
                        }
                    }
                    let s = set.downcast_ref::<Set>().unwrap();
                    Ok(match k {
                        "ready" => s.ready.clone().into(),
                        "size" => s.items.len().into(),
                        _ => JsString::from(if s.callbacks.is_some() {
                            "loading"
                        } else {
                            "loaded"
                        })
                        .into(),
                    })
                }),
            )
            .build();
            class.accessor(JsString::from(k), Some(get), None, ACCESS);
        }
        for (name, len) in [
            ("add", 1),
            ("delete", 1),
            ("has", 1),
            ("check", 1),
            ("load", 1),
            ("clear", 0),
            ("keys", 0),
            ("values", 0),
            ("entries", 0),
            ("forEach", 1),
        ] {
            class.method(
                JsString::from(name),
                len,
                NativeFunction::from_copy_closure(move |t, a, cx| match invoke(name, t, a, cx) {
                    Err(e) if name == "load" => Ok(JsPromise::reject(e, cx)?.into()),
                    result => result,
                }),
            );
        }
        Ok(())
    }
}
