// Event subclasses share the Event dispatch state.
use super::*;
use boa_engine::{
    JsSymbol,
    object::{IntegrityLevel, builtins::JsArray},
};

const MESSAGE: u8 = 0;
const PROGRESS: u8 = 1;
const ERROR: u8 = 2;
const REJECTION: u8 = 3;
const TOGGLE: u8 = 4;
const FONT: u8 = 5;
const FORM_DATA: u8 = 6;
const SUBMIT: u8 = 7;
const MOUSE: u8 = 8;
const ANIMATION: u8 = 9;
const TRANSITION: u8 = 10;
const PLAYBACK: u8 = 11;
use boa_engine::object::builtins::JsPromise;

#[derive(Trace, Finalize)]
pub(super) struct Fields {
    kind: u8,
    values: Vec<JsValue>,
}

pub(super) fn font_event(name: &str, faces: &[JsObject], cx: &mut Context) -> JsResult<JsObject> {
    create::<FONT>(name, vec![frozen_list(faces, cx)?], cx)
}
fn frozen_list(list: &[JsObject], cx: &mut Context) -> JsResult<JsValue> {
    let array = JsArray::from_iter(list.iter().cloned().map(JsValue::from), cx);
    array.set_integrity_level(IntegrityLevel::Frozen, cx)?;
    Ok(array.into())
}

#[derive(Trace, Finalize, JsData)]
struct Subclass<const KIND: u8>;

impl<const P: u8> Class for Subclass<P> {
    const NAME: &'static str = match P {
        PROGRESS => "ProgressEvent",
        ERROR => "ErrorEvent",
        REJECTION => "PromiseRejectionEvent",
        TOGGLE => "ToggleEvent",
        FONT => "FontFaceSetLoadEvent",
        FORM_DATA => "FormDataEvent",
        SUBMIT => "SubmitEvent",
        MOUSE => "MouseEvent",
        ANIMATION => "AnimationEvent",
        TRANSITION => "TransitionEvent",
        PLAYBACK => "AnimationPlaybackEvent",
        _ => "MessageEvent",
    };
    const LENGTH: usize = if P == REJECTION || P == FORM_DATA {
        2
    } else {
        1
    };
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn construct(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsObject> {
        let event = Event::construct(target, args, cx)?;
        let dict = args.get_or_undefined(1).as_object();
        let get = |key: &str, cx: &mut Context| match &dict {
            Some(o) => o.get(JsString::from(key), cx),
            None => Ok(JsValue::undefined()),
        };
        let values = if P == PLAYBACK {
            let time = |name: &str, cx: &mut Context| -> JsResult<JsValue> {
                let v = get(name, cx)?;
                if v.is_null_or_undefined() {
                    return Ok(JsValue::null());
                }
                let n = v.to_number(cx)?;
                if !n.is_finite() {
                    return Err(invalid("Expected a finite animation time"));
                }
                Ok(n.into())
            };
            vec![time("currentTime", cx)?, time("timelineTime", cx)?]
        } else if matches!(P, ANIMATION | TRANSITION) {
            let text = |key: &str, cx: &mut Context| -> JsResult<JsValue> {
                let v = get(key, cx)?;
                Ok(if v.is_undefined() {
                    js_string!().into()
                } else {
                    v.to_string(cx)?.into()
                })
            };
            let animation = animations::optional(get("animation", cx)?)?;
            let mut name = JsValue::undefined();
            if P == ANIMATION {
                name = text("animationName", cx)?;
            }
            let time = get("elapsedTime", cx)?;
            let seconds = if time.is_undefined() {
                0.
            } else {
                time.to_number(cx)?
            };
            if !seconds.is_finite() {
                return Err(invalid("Expected a finite elapsedTime"));
            }
            if P == TRANSITION {
                name = text("propertyName", cx)?;
            }
            vec![name, seconds.into(), text("pseudoElement", cx)?, animation]
        } else if P == MOUSE {
            vec![
                get("button", cx)?.to_i32(cx)?.into(),
                get("buttons", cx)?.to_u32(cx)?.into(),
                get("clientX", cx)?.to_i32(cx)?.into(),
                get("clientY", cx)?.to_i32(cx)?.into(),
                {
                    let value = get("relatedTarget", cx)?;
                    if value.is_null_or_undefined() {
                        JsValue::null()
                    } else {
                        storage(
                            &value
                                .as_object()
                                .ok_or_else(|| invalid("Expected EventTarget"))?,
                            cx,
                        )?;
                        value
                    }
                },
            ]
        } else if P == FORM_DATA {
            let data = get("formData", cx)?
                .as_object()
                .filter(crate::web_url::is_form_data)
                .ok_or_else(|| invalid("Expected FormData"))?;
            vec![data.into()]
        } else if P == SUBMIT {
            let v = get("submitter", cx)?;
            vec![if v.is_null_or_undefined() {
                JsValue::null()
            } else {
                dom::html_element(&v)?.into()
            }]
        } else if P == FONT {
            let input = get("fontfaces", cx)?;
            let items = if input.is_undefined() {
                vec![]
            } else {
                let method = input
                    .as_object()
                    .ok_or_else(crate::sequence::iter_error)?
                    .get(JsSymbol::iterator(), cx)?;
                crate::sequence::sequence(&input, &method, cx, |v, _| dom::fonts::face(v))?
            };
            vec![frozen_list(&items, cx)?]
        } else if P == REJECTION {
            let p = get("promise", cx)?;
            if p.is_undefined() {
                return Err(invalid("Missing required promise"));
            }
            vec![JsPromise::resolve(p, cx)?.into(), get("reason", cx)?]
        } else if P == TOGGLE {
            let state = |key: &str, cx: &mut Context| -> JsResult<JsString> {
                let v = get(key, cx)?;
                if v.is_undefined() {
                    Ok(js_string!())
                } else {
                    v.to_string(cx)
                }
            };
            let new = state("newState", cx)?;
            let old = state("oldState", cx)?;
            let source = get("source", cx)?;
            let source = if source.is_null_or_undefined() {
                JsValue::null()
            } else {
                let node = dom::node(&source)?;
                if dom::kind(&node) != 1 {
                    return Err(invalid("Expected Element"));
                }
                node.into()
            };
            vec![old.into(), new.into(), source]
        } else if P == ERROR {
            // ErrorEventInit dictionary members are read in lexical order.
            let col = get("colno", cx)?.to_u32(cx)?;
            let error = get("error", cx)?;
            let string = |key: &str, cx: &mut Context| -> JsResult<JsString> {
                let value = get(key, cx)?;
                if value.is_undefined() {
                    Ok(js_string!())
                } else {
                    value.to_string(cx)
                }
            };
            let file = string("filename", cx)?;
            let line = get("lineno", cx)?.to_u32(cx)?;
            let message = string("message", cx)?;
            vec![message.into(), file.into(), line.into(), col.into(), error]
        } else if P == PROGRESS {
            let number = |name: &str, cx: &mut Context| -> JsResult<JsValue> {
                let v = get(name, cx)?;
                if v.is_undefined() {
                    return Ok(0.into());
                }
                let n = v.to_number(cx)?;
                if !n.is_finite() {
                    return Err(invalid("Expected finite number"));
                }
                Ok(n.into())
            };
            vec![
                get("lengthComputable", cx)?.to_boolean().into(),
                number("loaded", cx)?,
                number("total", cx)?,
            ]
        } else {
            let string = |key: &str, cx: &mut Context| -> JsResult<JsValue> {
                let v = get(key, cx)?;
                Ok(if v.is_undefined() {
                    js_string!()
                } else {
                    v.to_string(cx)?
                }
                .into())
            };
            let value = get("data", cx)?;
            let last = string("lastEventId", cx)?;
            let origin = string("origin", cx)?;
            let items = get("ports", cx)?;
            let list = if items.is_undefined() {
                vec![]
            } else {
                let method = items
                    .as_object()
                    .ok_or_else(crate::sequence::iter_error)?
                    .get(JsSymbol::iterator(), cx)?;
                crate::sequence::sequence(&items, &method, cx, |v, _| {
                    v.as_object()
                        .filter(|o| o.is::<messaging::Port>())
                        .ok_or_else(|| invalid("Expected MessagePort"))
                })?
            };
            let source = get("source", cx)?;
            if !source.is_null_or_undefined() {
                receiver(&source, cx)?;
            }
            vec![
                if value.is_undefined() {
                    JsValue::null()
                } else {
                    value
                },
                origin,
                last,
                nullable(source.as_object()),
                frozen_list(&list, cx)?,
                JsValue::null(),
            ]
        };
        event.downcast_mut::<Event>().unwrap().fields = Some(Fields { kind: P, values });
        Ok(event)
    }
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Expected Event payload"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        let keys: &[&str] = if P == PLAYBACK {
            &["currentTime", "timelineTime"]
        } else if P == ANIMATION {
            &["animationName", "elapsedTime", "pseudoElement", "animation"]
        } else if P == TRANSITION {
            &["propertyName", "elapsedTime", "pseudoElement", "animation"]
        } else if P == MOUSE {
            &["button", "buttons", "clientX", "clientY", "relatedTarget"]
        } else if P == FORM_DATA {
            &["formData"]
        } else if P == SUBMIT {
            &["submitter"]
        } else if P == FONT {
            &["fontfaces"]
        } else if P == REJECTION {
            &["promise", "reason"]
        } else if P == TOGGLE {
            &["oldState", "newState", "source"]
        } else if P == ERROR {
            &["message", "filename", "lineno", "colno", "error"]
        } else if P == PROGRESS {
            &["lengthComputable", "loaded", "total"]
        } else {
            &[
                "data",
                "origin",
                "lastEventId",
                "source",
                "ports",
                "userActivation",
            ]
        };
        for (i, &key) in keys.iter().enumerate() {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let obj = this
                        .as_object()
                        .ok_or_else(|| invalid("Invalid receiver"))?;
                    let event = obj
                        .downcast_ref::<Event>()
                        .ok_or_else(|| invalid("Expected Event"))?;
                    let fields = event
                        .fields
                        .as_ref()
                        .filter(|f| f.kind == P)
                        .ok_or_else(|| invalid("Wrong event type"))?;
                    Ok(fields.values[i].clone())
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        Ok(())
    }
}

fn create<const P: u8>(name: &str, values: Vec<JsValue>, cx: &mut Context) -> JsResult<JsObject> {
    let mut e = Event::new(JsString::from(name), cx);
    e.bubbles = matches!(P, FORM_DATA | SUBMIT);
    e.composed = P == SUBMIT && !values[0].is_null();
    e.cancelable = P == SUBMIT || P == ERROR || (P == REJECTION && name == "unhandledrejection");
    e.fields = Some(Fields { kind: P, values });
    let obj = Event::from_data(e, cx)?;
    obj.set_prototype(Some(
        cx.get_global_class::<Subclass<P>>().unwrap().prototype(),
    ));
    Ok(obj)
}
pub(super) fn rejection(
    name: &str,
    promise: JsPromise,
    reason: JsValue,
    cx: &mut Context,
) -> JsResult<JsObject> {
    create::<REJECTION>(name, vec![promise.into(), reason], cx)
}
pub(super) fn toggle(old: bool, new: bool, cx: &mut Context) -> JsResult<JsObject> {
    let state = |open: bool| {
        JsValue::from(if open {
            js_string!("open")
        } else {
            js_string!("closed")
        })
    };
    create::<TOGGLE>("toggle", vec![state(old), state(new), JsValue::null()], cx)
}
pub(super) fn error(values: Vec<JsValue>, cx: &mut Context) -> JsResult<JsObject> {
    create::<ERROR>("error", values, cx)
}

pub(super) fn error_args(object: &JsObject) -> Option<Vec<JsValue>> {
    let e = object.downcast_ref::<Event>()?;
    let fields = e.fields.as_ref()?;
    (fields.kind == ERROR && e.name == js_string!("error")).then(|| fields.values.clone())
}

pub(super) fn message(data: JsValue, list: &[JsObject], cx: &mut Context) -> JsResult<JsObject> {
    create::<MESSAGE>(
        "message",
        vec![
            data,
            js_string!().into(),
            js_string!().into(),
            JsValue::null(),
            frozen_list(list, cx)?,
            JsValue::null(),
        ],
        cx,
    )
}
pub(super) fn progress(
    name: &str,
    loaded: usize,
    total: Option<usize>,
    cx: &mut Context,
) -> JsResult<JsObject> {
    create::<PROGRESS>(
        name,
        vec![
            total.is_some().into(),
            loaded.into(),
            total.unwrap_or_default().into(),
        ],
        cx,
    )
}
fn register<const P: u8>(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Subclass<P>>()?;
    let class = cx.get_global_class::<Subclass<P>>().unwrap();
    let base = cx.get_global_class::<Event>().unwrap();
    class.prototype().set_prototype(Some(base.prototype()));
    class.constructor().set_prototype(Some(base.constructor()));
    Ok(())
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    register::<ERROR>(cx)?;
    register::<REJECTION>(cx)?;
    register::<TOGGLE>(cx)?;
    register::<FONT>(cx)?;
    register::<FORM_DATA>(cx)?;
    register::<SUBMIT>(cx)?;
    register::<MOUSE>(cx)?;
    register::<ANIMATION>(cx)?;
    register::<TRANSITION>(cx)?;
    register::<PLAYBACK>(cx)?;
    register::<PROGRESS>(cx)?;
    register::<MESSAGE>(cx)
}

pub(super) fn form_data(data: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    create::<FORM_DATA>("formdata", vec![data.clone().into()], cx)
}
pub(super) fn submit(submitter: Option<JsObject>, cx: &mut Context) -> JsResult<JsObject> {
    create::<SUBMIT>("submit", vec![nullable(submitter)], cx)
}

// Blink core/events/{animation,transition}_event.cc. UA dispatch uses
// the native constructors, independently of script's EventInit defaults.
pub(super) fn playback_event(
    name: &str,
    current: Option<f64>,
    timeline: Option<f64>,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let value = |ms: Option<f64>| ms.map_or_else(JsValue::null, JsValue::from);
    create::<PLAYBACK>(name, vec![value(current), value(timeline)], cx)
}

pub(super) fn effect(
    name: &str,
    key: &str,
    elapsed: f64,
    pseudo: &str,
    animation: JsObject,
    cx: &mut Context,
) -> JsResult<JsObject> {
    let fields = vec![
        JsString::from(key).into(),
        elapsed.into(),
        JsString::from(pseudo).into(),
        animation.into(),
    ];
    let event = if name.starts_with("animation") {
        create::<ANIMATION>(name, fields, cx)?
    } else {
        create::<TRANSITION>(name, fields, cx)?
    };
    let mut data = event.downcast_mut::<Event>().unwrap();
    data.bubbles = true;
    data.cancelable = true;
    drop(data);
    Ok(event)
}

pub(super) fn mouse_click(cx: &mut Context) -> JsResult<JsObject> {
    let mut fields = vec![0.into(); 4];
    fields.push(JsValue::null());
    let event = create::<MOUSE>("click", fields, cx)?;
    {
        let mut e = event.downcast_mut::<Event>().unwrap();
        e.bubbles = true;
        e.cancelable = true;
        e.composed = true;
    }
    Ok(event)
}
pub(super) fn is_click(e: &Event) -> bool {
    e.name == "click" && e.fields.as_ref().is_some_and(|f| f.kind == MOUSE)
}

// ShadowRootReferenceTarget is enabled for the corresponding Blink tests.
// A native submit event and its submitter retarget to the same host.
pub(super) fn local_submit(e: &Event) -> bool {
    e.fields
        .as_ref()
        .is_some_and(|f| f.kind == SUBMIT && !f.values[0].is_null())
}

pub(super) fn related(e: &Event) -> Option<JsObject> {
    e.fields.as_ref().filter(|f| f.kind == MOUSE)?.values[4].as_object()
}
pub(super) fn set_related(e: &mut Event, value: Option<JsObject>) {
    if let Some(fields) = e.fields.as_mut().filter(|f| f.kind == MOUSE) {
        fields.values[4] = nullable(value);
    }
}
