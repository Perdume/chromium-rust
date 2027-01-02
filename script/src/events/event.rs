// Blink core/dom/events/event.cc and custom_event.cc. See upstream/NOTICES.
use super::*;
use boa_engine::object::builtins::JsArray;

#[derive(Trace, Finalize, JsData)]
pub(super) struct Event {
    pub name: JsString,
    pub target: Option<JsObject>,
    pub current: Option<JsObject>,
    pub path: Vec<JsObject>,
    pub path_index: usize,
    pub closed_ranges: Vec<(usize, usize)>,
    pub phase: u8,
    pub initialized: bool,
    pub trusted: bool,
    pub bubbles: bool,
    pub cancelable: bool,
    pub composed: bool,
    pub stopped: bool,
    pub immediate: bool,
    pub canceled: bool,
    pub passive: bool,
    timestamp: f64,
    detail: Option<JsValue>,
    pub fields: Option<payload::Fields>,
}

impl Event {
    pub fn new(name: JsString, cx: &Context) -> Self {
        Self {
            name,
            target: None,
            current: None,
            path: Vec::new(),
            path_index: 0,
            closed_ranges: vec![],
            phase: 0,
            initialized: true,
            trusted: false,
            bubbles: false,
            cancelable: false,
            composed: false,
            stopped: false,
            immediate: false,
            canceled: false,
            passive: false,
            timestamp: crate::timers::timestamp(cx),
            detail: None,
            fields: None,
        }
    }

    pub fn prevent(&mut self) {
        if self.cancelable && !self.passive {
            self.canceled = true;
        }
    }

    fn get(&self, name: &str) -> JsValue {
        match name {
            "type" => self.name.clone().into(),
            "target" | "srcElement" => nullable(self.target.clone()),
            "currentTarget" => nullable(self.current.clone()),
            "eventPhase" => self.phase.into(),
            "bubbles" => self.bubbles.into(),
            "cancelable" => self.cancelable.into(),
            "composed" => self.composed.into(),
            "cancelBubble" => self.stopped.into(),
            "defaultPrevented" => self.canceled.into(),
            "returnValue" => (!self.canceled).into(),
            "timeStamp" => self.timestamp.into(),
            "isTrusted" => self.trusted.into(),
            _ => unreachable!(),
        }
    }
}

fn event(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Event>())
        .ok_or_else(|| invalid("Expected Event"))
}

fn init(this: &JsValue, args: &[JsValue], cx: &mut Context, custom: bool) -> JsResult<JsValue> {
    let object = event(this)?;
    let name = required(args, 0)?.to_string(cx)?;
    let mut e = object.downcast_mut::<Event>().unwrap();
    if custom && e.detail.is_none() {
        return Err(invalid("Expected CustomEvent"));
    }
    if e.phase == 0 {
        e.initialized = true;
        e.stopped = false;
        e.immediate = false;
        e.canceled = false;
        e.trusted = false;
        e.name = name;
        e.bubbles = args.get_or_undefined(1).to_boolean();
        e.cancelable = args.get_or_undefined(2).to_boolean();
        if custom {
            e.detail = Some(detail(args.get_or_undefined(3)));
        }
    }
    Ok(JsValue::undefined())
}

fn detail(v: &JsValue) -> JsValue {
    if v.is_undefined() {
        JsValue::null()
    } else {
        v.clone()
    }
}

impl Class for Event {
    const NAME: &'static str = "Event";
    const LENGTH: usize = 1;
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let name = required(args, 0)?.to_string(cx)?;
        let mut e = Self::new(name, cx);
        let options = args.get_or_undefined(1);
        if let Some(dict) = options.as_object() {
            e.bubbles = dict.get(js_string!("bubbles"), cx)?.to_boolean();
            e.cancelable = dict.get(js_string!("cancelable"), cx)?.to_boolean();
            e.composed = dict.get(js_string!("composed"), cx)?.to_boolean();
        } else if !options.is_null_or_undefined() {
            return Err(invalid("Expected an EventInit dictionary"));
        }
        Ok(e)
    }
    fn object_constructor(
        instance: &JsObject<Self>,
        _: &[JsValue],
        cx: &mut Context,
    ) -> JsResult<()> {
        let trusted = cx.get_data::<State>().unwrap().trusted.clone();
        instance.clone().upcast().define_property_or_throw(
            js_string!("isTrusted"),
            PropertyDescriptor::builder().get(trusted).enumerable(true),
            cx,
        )?;
        Ok(())
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        for (key, value) in [
            ("NONE", 0),
            ("CAPTURING_PHASE", 1),
            ("AT_TARGET", 2),
            ("BUBBLING_PHASE", 3),
        ] {
            class
                .property(JsString::from(key), value, Attribute::ENUMERABLE)
                .static_property(JsString::from(key), value, Attribute::ENUMERABLE);
        }
        for name in [
            "type",
            "target",
            "currentTarget",
            "srcElement",
            "eventPhase",
            "bubbles",
            "cancelable",
            "composed",
            "cancelBubble",
            "defaultPrevented",
            "returnValue",
            "timeStamp",
        ] {
            let get = getter(name, class.context());
            let set = matches!(name, "cancelBubble" | "returnValue").then(|| {
                FunctionObjectBuilder::new(
                    class.context().realm(),
                    NativeFunction::from_copy_closure(move |this, args, _| {
                        let object = event(this)?;
                        let mut e = object.downcast_mut::<Self>().unwrap();
                        let flag = args.get_or_undefined(0).to_boolean();
                        if name == "cancelBubble" {
                            e.stopped |= flag;
                        } else if !flag {
                            e.prevent();
                        }
                        Ok(JsValue::undefined())
                    }),
                )
                .length(1)
                .build()
            });
            class.accessor(JsString::from(name), Some(get), set, ACCESS);
        }
        class
            .method(
                js_string!("initEvent"),
                1,
                NativeFunction::from_fn_ptr(|t, a, c| init(t, a, c, false)),
            )
            .method(
                js_string!("composedPath"),
                0,
                NativeFunction::from_fn_ptr(|t, _, cx| {
                    let o = event(t)?;
                    let path = {
                        let e = o.downcast_ref::<Self>().unwrap();
                        e.path
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| {
                                !e.closed_ranges.iter().any(|&(start, end)| {
                                    (start..end).contains(i)
                                        && !(start..end).contains(&e.path_index)
                                })
                            })
                            .map(|(_, v)| v.clone())
                            .collect::<Vec<_>>()
                    };
                    Ok(JsArray::from_iter(path.into_iter().map(JsValue::from), cx).into())
                }),
            )
            .method(
                js_string!("preventDefault"),
                0,
                NativeFunction::from_fn_ptr(|t, _, _| {
                    event(t)?.downcast_mut::<Self>().unwrap().prevent();
                    Ok(JsValue::undefined())
                }),
            );
        for (name, immediate) in [
            ("stopPropagation", false),
            ("stopImmediatePropagation", true),
        ] {
            class.method(
                JsString::from(name),
                0,
                NativeFunction::from_copy_closure(move |t, _, _| {
                    let object = event(t)?;
                    let mut e = object.downcast_mut::<Self>().unwrap();
                    e.stopped = true;
                    e.immediate |= immediate;
                    Ok(JsValue::undefined())
                }),
            );
        }
        Ok(())
    }
}

pub(super) fn getter(name: &'static str, cx: &Context) -> JsFunction {
    FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_copy_closure(move |t, _, _| {
            Ok(event(t)?.downcast_ref::<Event>().unwrap().get(name))
        }),
    )
    .name(JsString::from(format!("get {name}")))
    .build()
}

// Both constructors use one Event payload, including when subclassed from JS.
#[derive(Trace, Finalize, JsData)]
pub(super) struct Custom;
impl Class for Custom {
    const NAME: &'static str = "CustomEvent";
    const LENGTH: usize = 1;
    fn construct(new_target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsObject> {
        let obj = Event::construct(new_target, args, cx)?;
        let value = if let Some(options) = args.get_or_undefined(1).as_object() {
            detail(&options.get(js_string!("detail"), cx)?)
        } else {
            JsValue::null()
        };
        obj.downcast_mut::<Event>().unwrap().detail = Some(value);
        Ok(obj)
    }
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("CustomEvent needs an Event payload"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        let get = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(|t, _, _| {
                event(t)?
                    .downcast_ref::<Event>()
                    .unwrap()
                    .detail
                    .clone()
                    .ok_or_else(|| invalid("Expected CustomEvent"))
            }),
        )
        .build();
        class
            .accessor(js_string!("detail"), Some(get), None, ACCESS)
            .method(
                js_string!("initCustomEvent"),
                1,
                NativeFunction::from_fn_ptr(|t, a, c| init(t, a, c, true)),
            );
        Ok(())
    }
}

pub(super) fn create(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let name = required(args, 0)?
        .to_string(cx)?
        .to_std_string_escaped()
        .to_ascii_lowercase();
    let mut e = Event::new(js_string!(""), cx);
    e.initialized = false;
    let custom = name == "customevent";
    if custom {
        e.detail = Some(JsValue::null());
    } else if !matches!(name.as_str(), "event" | "events" | "htmlevents") {
        return Err(exception("NotSupportedError", cx)?);
    }
    let object = Event::from_data(e, cx)?;
    if custom {
        object.set_prototype(Some(cx.get_global_class::<Custom>().unwrap().prototype()));
    }
    Ok(object.into())
}

pub(super) use super::exception::create as exception;
