// FontFaceSetDocument. The CSS-connected prefix survives clear() and delete().
// A pending ready promise belongs to the whole loading cycle.
use super::*;
use crate::pair_iterable::PairIterable;
use blink_media::sheets::{Item, Library, Walk};

#[derive(PartialEq)]
struct Source {
    node: JsObject,
    path: Vec<usize>,
    base: url::Url,
    text: String,
}

pub(super) struct Registry {
    pub doc: JsObject,
    set: JsObject,
    sheets: Vec<(Source, Option<JsObject>)>,
    external: Library,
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
    loading: bool,
    loading_event: bool,
    wait_for_load: bool,
}
pub(crate) fn install(doc: &JsObject, cx: &mut Context, wait_for_load: bool) -> JsResult<()> {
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
            loading: false,
            loading_event: false,
            wait_for_load,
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
pub(super) fn external(sheets: &serde_json::Value, cx: &mut Context) -> JsResult<()> {
    let reg = cx.host_defined_mut().get_mut::<Registry>().unwrap();
    reg.external = serde_json::from_value(sheets.clone())
        .map_err(|_| invalid("Malformed stylesheet snapshot"))?;
    Ok(())
}

fn stylesheet(
    node: JsObject,
    walk: &mut Walk<'_>,
    base: &url::Url,
    screen: blink_media::Media,
    sources: &mut Vec<Source>,
    queries: &crate::css::Queries,
) -> Option<()> {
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
    let mut collect = |item: Item<'_>| {
        if let Item::Face(path, url, text) = item
            && sources.len() < 1024
        {
            sources.push(Source {
                node: node.clone(),
                path: path.to_owned(),
                base: url.clone(),
                text: text.to_owned(),
            });
        }
    };
    if !link {
        let rules = blink_media::sheets::parse(
            &scripts::text(&node).to_std_string_lossy(),
            &|kind, text| queries.matches(kind, text),
        );
        walk.rules(base, &rules, &mut collect);
        return Some(());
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
    walk.linked(base.join(&href).ok()?, &mut collect);
    Some(())
}

pub(super) fn refresh(cx: &mut Context) -> JsResult<JsObject> {
    let reg = registry(cx);
    let doc = reg.doc.clone();
    let set = reg.set.clone();
    let base = url::Url::parse(&scripts::base_uri(&doc, cx))
        .map_err(|_| invalid("Invalid document URL"))?;
    let screen = crate::media::screen(cx);
    let mut walk = Walk::new(&reg.external, screen);
    let mut styles = vec![];
    for node in descendants(&doc) {
        stylesheet(
            node,
            &mut walk,
            &base,
            screen,
            &mut styles,
            cx.get_data::<crate::css::Queries>().unwrap(),
        );
        if styles.len() >= 1024 {
            break;
        }
    }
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
        let face =
            if let Some((_, face)) = registry(cx).sheets.iter().find(|(old, _)| *old == source) {
                face.clone()
            } else {
                css::face_rule(&source.text, &source.base)
                    .map(|f| Face::from_data(f, cx))
                    .transpose()?
            };
        linked.extend(face.iter().cloned());
        sheets.push((source, face));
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
// A pending initial ready promise is independent of the loading status.
// It can resolve after window.load without any loading events.
fn ensure_pending(s: &mut Set, cx: &mut Context) {
    if s.callbacks.is_none() {
        let (p, callbacks) = JsPromise::new_pending(cx);
        s.ready = p;
        s.callbacks = Some(callbacks);
    }
}

pub(crate) fn window_loaded(cx: &mut Context) {
    let set = registry(cx).set.clone();
    set.downcast_mut::<Set>().unwrap().wait_for_load = false;
    done(&set, cx);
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
    if !s.loading {
        s.loading = true;
        s.loading_event = true;
        ensure_pending(&mut s, cx);
        drop(s);
        crate::timers::queue_task(cx, move |cx| {
            set.downcast_mut::<Set>().unwrap().loading_event = false;
            fire(&set, "loading", &[], cx)?;
            done(&set, cx);
            Ok(JsValue::undefined())
        });
    }
    Ok(())
}
impl Set {
    fn should_signal_ready(&self) -> bool {
        self.pending.is_empty() && (self.loading || self.callbacks.is_some())
    }
}
fn ready_after_layout(
    set: &JsObject,
    cx: &mut Context,
    update: impl FnOnce(&mut Context) -> JsResult<()>,
) -> JsResult<bool> {
    if !set.downcast_ref::<Set>().unwrap().should_signal_ready() {
        return Ok(false);
    }
    update(cx)?;
    let s = set.downcast_ref::<Set>().unwrap();
    Ok(!s.loading_event && s.should_signal_ready())
}
fn done(set: &JsObject, cx: &mut Context) {
    let mut s = set.downcast_mut::<Set>().unwrap();
    if s.wait_for_load || !s.should_signal_ready() || s.queued {
        return;
    }
    s.queued = true;
    let set = set.clone();
    crate::timers::queue_task(cx, move |cx| {
        // A style change since the task was queued may start another
        // load. Recheck the pending list after updating layout.
        let ready = ready_after_layout(&set, cx, layout::flush);
        let (loading, ok, errors) = {
            let mut s = set.downcast_mut::<Set>().unwrap();
            s.queued = false;
            if !ready? {
                return Ok(JsValue::undefined());
            }
            (
                std::mem::take(&mut s.loading),
                std::mem::take(&mut s.success),
                std::mem::take(&mut s.failed),
            )
        };
        if loading {
            fire(&set, "loadingdone", &ok, cx)?;
        }
        if !errors.is_empty() {
            fire(&set, "loadingerror", &errors, cx)?;
        }
        // Blink resolves the pending promise after both events. A load
        // started inside either handler still sees the same promise.
        let callbacks = set.downcast_mut::<Set>().unwrap().callbacks.take();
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
                    if k == "ready" {
                        let mut s = set.downcast_mut::<Set>().unwrap();
                        if s.wait_for_load {
                            ensure_pending(&mut s, cx);
                        } else if s.callbacks.is_none() {
                            drop(s);
                            layout::flush(cx)?;
                        }
                    }
                    let s = set.downcast_ref::<Set>().unwrap();
                    Ok(match k {
                        "ready" => s.ready.clone().into(),
                        "size" => s.items.len().into(),
                        _ => JsString::from(if s.loading { "loading" } else { "loaded" }).into(),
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

#[test]
#[ignore = "requires upstream/compare-font-ready.sh"]
fn blink_ready() {
    let mut realm = crate::Realm::new(&serde_json::json!({"nodes":[],"virtualTime":true})).unwrap();
    let cx = &mut realm.cx;
    let set = registry(cx).set.clone();
    let configure = |bits: usize, cx: &mut Context| {
        let mut s = set.downcast_mut::<Set>().unwrap();
        s.loading = bits & 1 != 0;
        s.callbacks = None;
        if bits & 2 != 0 {
            ensure_pending(&mut s, cx);
        }
        s.pending.clear();
        if bits & 4 != 0 {
            s.pending.push(registry(cx).doc.clone());
        }
        s.loading_event = bits & 8 != 0;
    };
    let vectors = std::fs::read(std::env::var_os("BLINK_FONT_READY_VECTORS").unwrap()).unwrap();
    assert_eq!(vectors.len(), 128);
    for (n, expected) in vectors.into_iter().enumerate() {
        configure(n, cx);
        let mut result = 0;
        let fire = ready_after_layout(&set, cx, |cx| {
            result |= 1;
            configure(n >> 3, cx);
            Ok(())
        })
        .unwrap();
        assert_eq!(result | (u8::from(fire) * 2), expected, "mask {n}");
    }
}
