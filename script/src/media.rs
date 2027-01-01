// Rust port of Blink MediaQueryMatcher, MediaQueryList and related callback
// processing in PageAnimator. See upstream/NOTICES and LGPL-2.1.
use blink_media::Media;
use boa_engine::{
    Context, JsArgs, JsData, JsNativeError, JsResult, JsString, JsValue, NativeFunction,
    class::{Class, ClassBuilder},
    js_string,
    object::{FunctionObjectBuilder, JsObject},
    property::{Attribute, PropertyDescriptor},
};
use boa_gc::{Finalize, Trace};
use std::collections::BTreeMap;

#[derive(Default)]
struct Matcher {
    view: Option<Media>,
    revision: u64,
    next_id: u64,
    // Blink keeps lists alive only while they have listeners. Track them
    // in order of creation, independently of listener registration order.
    active: BTreeMap<u64, JsObject>,
    pending: BTreeMap<u64, JsObject>,
    resize: bool,
}
impl Matcher {
    fn get(cx: &mut Context) -> &mut Self {
        cx.host_defined_mut().get_mut::<Self>().unwrap()
    }
    fn screen(&self) -> Media {
        self.view.unwrap_or(Media {
            width: 0.,
            height: 0.,
            dpr: 1.,
        })
    }
}

#[derive(Trace, Finalize)]
struct Listener {
    serial: u64,
    callback: JsObject,
    once: bool,
    capture: bool,
    attribute: bool,
}

#[derive(Trace, Finalize, JsData)]
struct List {
    id: u64,
    source: String,
    text: JsString,
    revision: u64,
    matched: bool,
    serial: u64,
    listeners: Vec<Listener>,
}

impl List {
    fn evaluate(&mut self, view: Media, revision: u64) -> bool {
        if self.revision != revision {
            self.matched = view.matches(&self.source);
            self.revision = revision;
        }
        self.matched
    }
}

fn matches_now(target: &JsObject, cx: &mut Context) -> bool {
    let state = Matcher::get(cx);
    target
        .downcast_mut::<List>()
        .unwrap()
        .evaluate(state.screen(), state.revision)
}

fn receiver(this: &JsValue) -> JsResult<JsObject> {
    this.as_object().filter(|o| o.is::<List>()).ok_or_else(|| {
        JsNativeError::typ()
            .with_message("Expected MediaQueryList")
            .into()
    })
}

fn match_media(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let input = args
        .first()
        .ok_or_else(|| JsNativeError::typ().with_message("Missing media query"))?;
    let source = input.to_string(cx)?.to_std_string_escaped();
    let matcher = Matcher::get(cx);
    let (matched, text) = matcher.screen().evaluate(&source);
    matcher.next_id += 1;
    let list = List {
        id: matcher.next_id,
        source,
        text: text.into(),
        matched,
        revision: matcher.revision,
        serial: 0,
        listeners: Vec::new(),
    };
    Ok(List::from_data(list, cx)?.into())
}

fn track(object: &JsObject, cx: &mut Context) {
    matches_now(object, cx);
    let list = object.downcast_ref::<List>().unwrap();
    let active = &mut Matcher::get(cx).active;
    if list.listeners.is_empty() {
        active.remove(&list.id);
    } else {
        active.insert(list.id, object.clone());
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Add,
    Remove,
    Set,
}

fn listen(
    this: &JsValue,
    args: &[JsValue],
    cx: &mut Context,
    action: Action,
    legacy: bool,
) -> JsResult<JsValue> {
    let object = receiver(this)?;
    let offset = usize::from(!legacy);
    let raw = args
        .get(offset)
        .ok_or_else(|| JsNativeError::typ().with_message("Missing event listener"))?;
    if !legacy && args[0].to_string(cx)? != js_string!("change") {
        return Ok(JsValue::undefined());
    }
    let callback = raw.as_object();
    if action != Action::Set && !raw.is_null_or_undefined() && callback.is_none() {
        return Err(JsNativeError::typ()
            .with_message("Expected an event listener")
            .into());
    }
    let (capture, once) = if !legacy && let Some(opts) = args.get(2) {
        if let Some(o) = opts.as_object() {
            let capture = o.get(js_string!("capture"), cx)?.to_boolean();
            (
                capture,
                action == Action::Add && o.get(js_string!("once"), cx)?.to_boolean(),
            )
        } else {
            (opts.to_boolean(), false)
        }
    } else {
        (false, false)
    };
    {
        let mut list = object.downcast_mut::<List>().unwrap();
        let attribute = action == Action::Set;
        let index = list.listeners.iter().position(|entry| {
            if attribute {
                entry.attribute
            } else {
                !entry.attribute
                    && entry.capture == capture
                    && callback
                        .as_ref()
                        .is_some_and(|f| JsObject::equals(f, &entry.callback))
            }
        });
        let callback = callback.filter(|f| !attribute || f.is_callable());
        match (index, action, callback) {
            (Some(i), Action::Remove, _) | (Some(i), Action::Set, None) => {
                list.listeners.remove(i);
            }
            (Some(i), Action::Set, Some(f)) => list.listeners[i].callback = f,
            (None, Action::Add | Action::Set, Some(callback)) => {
                list.serial += 1;
                let serial = list.serial;
                list.listeners.push(Listener {
                    serial,
                    callback,
                    once,
                    capture,
                    attribute,
                });
            }
            _ => {}
        }
    }
    track(&object, cx);
    Ok(JsValue::undefined())
}

impl Class for List {
    const NAME: &'static str = "MediaQueryList";
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(JsNativeError::typ()
            .with_message("Illegal constructor")
            .into())
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let realm = class.context().realm();
        let getter = |f| FunctionObjectBuilder::new(realm, NativeFunction::from_fn_ptr(f)).build();
        let media = getter(|this, _, _| {
            Ok(receiver(this)?
                .downcast_ref::<List>()
                .unwrap()
                .text
                .clone()
                .into())
        });
        let matches = getter(|this, _, cx| {
            let target = receiver(this)?;
            Ok(matches_now(&target, cx).into())
        });
        let get_handler = getter(|this, _, _| {
            let target = receiver(this)?;
            let list = target.downcast_ref::<List>().unwrap();
            Ok(list
                .listeners
                .iter()
                .find(|l| l.attribute)
                .map(|l| l.callback.clone().into())
                .unwrap_or_else(JsValue::null))
        });
        let set_handler = FunctionObjectBuilder::new(
            realm,
            NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, Action::Set, true)),
        )
        .length(1)
        .build();
        let flags = Attribute::CONFIGURABLE | Attribute::ENUMERABLE;
        class
            .accessor(js_string!("media"), Some(media), None, flags)
            .accessor(js_string!("matches"), Some(matches), None, flags)
            .accessor(
                js_string!("onchange"),
                Some(get_handler),
                Some(set_handler),
                flags,
            )
            .method(
                js_string!("addListener"),
                1,
                NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, Action::Add, true)),
            )
            .method(
                js_string!("removeListener"),
                1,
                NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, Action::Remove, true)),
            )
            .method(
                js_string!("addEventListener"),
                2,
                NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, Action::Add, false)),
            )
            .method(
                js_string!("removeEventListener"),
                2,
                NativeFunction::from_fn_ptr(|t, a, c| listen(t, a, c, Action::Remove, false)),
            );
        Ok(())
    }
}

#[derive(Trace, Finalize, JsData)]
struct ChangeEvent {
    name: JsString,
    media: JsString,
    matches: bool,
    bubbles: bool,
    cancelable: bool,
    target: Option<JsObject>,
    dispatching: bool,
}

impl Class for ChangeEvent {
    const NAME: &'static str = "MediaQueryListEvent";
    const LENGTH: usize = 1;
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|t, _, _| {
                let obj = t
                    .as_object()
                    .ok_or_else(|| JsNativeError::typ().with_message("Invalid event"))?;
                let event = obj
                    .downcast_ref::<Self>()
                    .ok_or_else(|| JsNativeError::typ().with_message("Invalid event"))?;
                Ok(event
                    .target
                    .clone()
                    .filter(|_| event.dispatching)
                    .map(JsValue::from)
                    .unwrap_or_else(JsValue::null))
            }),
        )
        .build();
        let matches = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|this, _, cx| {
                let object = this
                    .as_object()
                    .ok_or_else(|| JsNativeError::typ().with_message("Invalid event"))?;
                let e = object
                    .downcast_ref::<Self>()
                    .ok_or_else(|| JsNativeError::typ().with_message("Invalid event"))?;
                // Blink-generated events refer back to their list. Events
                // constructed in JS retain the value in the init dictionary.
                Ok(e.target
                    .as_ref()
                    .map_or(e.matches, |list| matches_now(list, cx))
                    .into())
            }),
        )
        .build();
        class.accessor(
            js_string!("matches"),
            Some(matches),
            None,
            Attribute::ENUMERABLE,
        );
        class.accessor(
            js_string!("currentTarget"),
            Some(getter),
            None,
            Attribute::ENUMERABLE,
        );
        Ok(())
    }
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let name = args
            .first()
            .ok_or_else(|| JsNativeError::typ().with_message("Missing event type"))?
            .to_string(cx)?;
        let init = args.get_or_undefined(1);
        if !init.is_null_or_undefined() && !init.is_object() {
            return Err(JsNativeError::typ()
                .with_message("Expected event dictionary")
                .into());
        }
        let mut member = |key: JsString| {
            if let Some(o) = init.as_object() {
                o.get(key, cx)
            } else {
                Ok(JsValue::undefined())
            }
        };
        let bubbles = member(js_string!("bubbles"))?.to_boolean();
        let cancelable = member(js_string!("cancelable"))?.to_boolean();
        let matches = member(js_string!("matches"))?.to_boolean();
        let value = member(js_string!("media"))?;
        let media = if value.is_undefined() {
            js_string!("")
        } else {
            value.to_string(cx)?
        };
        Ok(Self {
            name,
            media,
            matches,
            bubbles,
            cancelable,
            target: None,
            dispatching: false,
        })
    }
    fn object_constructor(
        instance: &JsObject<Self>,
        _: &[JsValue],
        cx: &mut Context,
    ) -> JsResult<()> {
        let object = instance.clone().upcast();
        let props = {
            let e = object.downcast_ref::<Self>().unwrap();
            let target = e
                .target
                .clone()
                .map(JsValue::from)
                .unwrap_or_else(JsValue::null);
            [
                ("type", e.name.clone().into()),
                ("media", e.media.clone().into()),
                ("bubbles", e.bubbles.into()),
                ("cancelable", e.cancelable.into()),
                ("isTrusted", e.target.is_some().into()),
                ("target", target),
            ]
        };
        for (key, value) in props {
            object.define_property_or_throw(
                JsString::from(key),
                PropertyDescriptor::builder().value(value).enumerable(true),
                cx,
            )?;
        }
        Ok(())
    }
}

pub fn install(cx: &mut Context) -> JsResult<()> {
    cx.insert_data(Matcher::default());
    cx.register_global_class::<List>()?;
    cx.register_global_class::<ChangeEvent>()?;
    cx.register_global_builtin_callable(
        js_string!("matchMedia"),
        1,
        NativeFunction::from_fn_ptr(match_media),
    )
}

pub(crate) fn screen(cx: &Context) -> Media {
    cx.get_data::<Matcher>().unwrap().screen()
}

pub fn update(cx: &mut Context, view: Media) {
    let matcher = Matcher::get(cx);
    if matcher.view == Some(view) {
        return;
    }
    matcher.revision += 1;
    let previous = matcher.view.replace(view);
    let Some(previous) = previous else {
        return;
    };
    matcher.resize |= previous.width != view.width || previous.height != view.height;
    for (id, target) in &matcher.active {
        let mut list = target.downcast_mut::<List>().unwrap();
        let old = list.matched;
        if old != list.evaluate(view, matcher.revision) {
            matcher.pending.insert(*id, target.clone());
        }
    }
    if matcher.resize || !matcher.pending.is_empty() {
        crate::timers::frames::request_update(cx);
    }
}

fn change(target: JsObject, cx: &mut Context) -> JsResult<()> {
    let (media, matches, ids) = {
        let list = target.downcast_ref::<List>().unwrap();
        let mut ids = list
            .listeners
            .iter()
            .map(|l| (l.serial, l.capture))
            .collect::<Vec<_>>();
        ids.sort_by_key(|(_, capture)| !capture);
        (list.text.clone(), list.matched, ids)
    };
    let event = ChangeEvent::from_data(
        ChangeEvent {
            name: js_string!("change"),
            media,
            matches,
            bubbles: false,
            cancelable: false,
            target: Some(target.clone()),
            dispatching: true,
        },
        cx,
    )?;
    let args = [JsValue::from(event.clone())];
    for (serial, _) in ids {
        let callback = {
            let mut list = target.downcast_mut::<List>().unwrap();
            let Some(i) = list.listeners.iter().position(|l| l.serial == serial) else {
                continue;
            };
            let callback = list.listeners[i].callback.clone();
            if list.listeners[i].once {
                list.listeners.remove(i);
            }
            callback
        };
        track(&target, cx);
        let result = if callback.is_callable() {
            callback.call(&target.clone().into(), &args, cx)
        } else {
            callback.get(js_string!("handleEvent"), cx).and_then(|f| {
                let method = f
                    .as_callable()
                    .ok_or_else(|| JsNativeError::typ().with_message("Missing handleEvent"))?;
                method.call(&callback.into(), &args, cx)
            })
        };
        if let Err(e) = result {
            crate::report_exception(e, cx);
        }
        crate::events::rejections::microtask_checkpoint(cx)?;
    }
    event.downcast_mut::<ChangeEvent>().unwrap().dispatching = false;
    Ok(())
}

// PageAnimator steps 8 and 10 precede the animation callback snapshot.
pub fn notify(cx: &mut Context) -> JsResult<()> {
    let Some(state) = cx.host_defined_mut().get_mut::<Matcher>() else {
        return Ok(());
    };
    let resize = std::mem::take(&mut state.resize);
    let pending = std::mem::take(&mut state.pending);
    if resize {
        let window = cx.global_object();
        crate::dispatch(&window, &window, "resize", cx)?;
        crate::events::rejections::microtask_checkpoint(cx)?;
    }
    for target in pending.into_values() {
        change(target, cx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{Realm, timers};
    use boa_engine::Source;
    use serde_json::json;

    fn create(code: &str) -> Realm {
        let input = json!({"virtualTime":true,"viewport":[480,320,1],"nodes":[],"selectors":{}});
        let mut page = Realm::new(&input).unwrap();
        page.execute(&input).unwrap();
        page.cx.eval(Source::from_bytes(code)).unwrap();
        page.cx.run_jobs().unwrap();
        page
    }

    fn read(page: &mut Realm, expr: &str) -> String {
        page.cx
            .eval(Source::from_bytes(expr))
            .unwrap()
            .to_string(&mut page.cx)
            .unwrap()
            .to_std_string_escaped()
    }

    #[test]
    fn resize_change_microtasks_and_frame_order() {
        let mut page = create(
            r#"
            let log='', event;
            const query=matchMedia('ALL and ( MIN-WIDTH : 600PX )');
            const other=matchMedia('(width >= 600px)');
            other.addListener(() => log += 'D');
            function fn(e) {
                if (this===query && e.target===query && e.currentTarget===query && e.isTrusted &&
                    e instanceof MediaQueryListEvent && e.type==='change' && e.matches && e.media===query.media) {
                    event = Object.freeze(e);
                    log+='B';
                }
                queueMicrotask(()=>log+='C');
            }
            query.addListener(fn);
            query.addEventListener('change',fn);
            const resize = e => {
                if (e.target===window && query.matches && innerWidth===800) log+='A';
                requestAnimationFrame(()=>log+='F');
                removeEventListener('resize',resize);
            };
            addEventListener('resize',resize);
            requestAnimationFrame(()=>log+='E');
        "#,
        );
        assert_eq!(read(&mut page, "query.media"), "(min-width: 600px)");
        page.execute(&json!({"viewport":[800,320,1]})).unwrap();
        assert_eq!(read(&mut page, "[log, query.matches]"), ",true");
        timers::pump(&mut page.cx, 17).unwrap();
        assert_eq!(
            read(&mut page, "[log, event.currentTarget===null]"),
            "ABCDEF,true"
        );
        page.execute(&json!({"viewport":[810,350,1]})).unwrap();
        timers::pump(&mut page.cx, 34).unwrap();
        assert_eq!(read(&mut page, "log"), "ABCDEF");
    }

    #[test]
    fn handler_identity_removal_once_and_handle_event() {
        let mut page = create(
            r#"
            const m = matchMedia('(resolution >= 2dppx)');
            let log = '';
            const remove = ()=>log+='X';
            m.addListener(remove);
            m.removeEventListener('change',remove);
            m.addEventListener('change',{handleEvent(e){if (e.matches) log+='A'}},{once:true});
            m.onchange = remove;
            m.addListener(() => log+='C');
            m.onchange = e => log += e.matches ? 'B' : 'D';
            m.addEventListener('change',()=>{throw new Error('test')},{once:true});
            window.onresize=()=>log+='R';
        "#,
        );
        for (dpr, budget) in [(2, 17), (1, 34)] {
            page.execute(&json!({"viewport":[480,320,dpr]})).unwrap();
            timers::pump(&mut page.cx, budget).unwrap();
        }
        assert_eq!(read(&mut page, "log"), "ABCDC");
    }

    #[test]
    fn coalesce_and_cancel_without_losing_resize() {
        let mut page = create(
            r#"
            let count=0,changes=0;
            const m = matchMedia('(width > 500px)');
            m.addListener(()=>changes++);
            onresize=()=>count++;
            const id = requestAnimationFrame(()=>count+=100);
        "#,
        );
        for width in [510, 540, 601] {
            page.execute(&json!({"viewport":[width,320,1]})).unwrap();
        }
        read(&mut page, "cancelAnimationFrame(id)");
        timers::pump(&mut page.cx, 17).unwrap();
        assert_eq!(read(&mut page, "[count,changes]"), "1,1");
        assert_eq!(timers::next_delay(&page.cx), None);
    }

    #[test]
    fn live_event_matches_and_reactivated_listener() {
        let mut page = create(
            r#"
            const query=matchMedia('(min-width: 600px)');
            const synthetic=new MediaQueryListEvent('change',{matches:true});
            let first=null;
            let count=0;
            function onChange(e){ first??=e; count++; }
            query.addListener(onChange);
        "#,
        );
        page.execute(&json!({"viewport":[700,320,1]})).unwrap();
        timers::pump(&mut page.cx, 17).unwrap();
        assert_eq!(read(&mut page, "[first.matches, count]"), "true,1");
        read(&mut page, "query.removeListener(onChange)");
        page.execute(&json!({"viewport":[420,320,1]})).unwrap();
        timers::pump(&mut page.cx, 34).unwrap();
        read(&mut page, "query.addListener(onChange)");
        page.execute(&json!({"viewport":[425,320,1]})).unwrap();
        timers::pump(&mut page.cx, 50).unwrap();
        assert_eq!(
            read(&mut page, "[first.matches,synthetic.matches,count]"),
            "false,true,1"
        );
    }

    #[test]
    fn listener_lifetime_and_unobserved_list() {
        let mut page = create(
            r#"
            let q=matchMedia('(width: 600.5px)'), f=()=>{};
            q.addListener(f);
            q.removeListener(f);
            q.onchange=f;
            q.onchange=null;
            for(let i=0;i<200;i++) matchMedia("screen");
        "#,
        );
        assert!(super::Matcher::get(&mut page.cx).active.is_empty());
        page.execute(&json!({"viewport":[600.5,320,1]})).unwrap();
        assert_eq!(
            read(&mut page, "[innerWidth,q.matches,q===matchMedia(q.media)]"),
            "601,true,false"
        );
        for invalid in [
            "new MediaQueryList()",
            "matchMedia()",
            "matchMedia(Symbol())",
            "q.addListener(12)",
        ] {
            assert!(
                page.cx.eval(Source::from_bytes(invalid)).is_err(),
                "{invalid}"
            );
        }
    }
}
