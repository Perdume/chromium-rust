// MessageEvent and ProgressEvent share the Event dispatch state.
use super::*;
use boa_engine::{
    JsSymbol,
    object::{IntegrityLevel, builtins::JsArray},
};

#[derive(Trace, Finalize)]
pub(super) struct Fields {
    progress: bool,
    values: Vec<JsValue>,
}

fn ports(list: &[JsObject], cx: &mut Context) -> JsResult<JsValue> {
    let array = JsArray::from_iter(list.iter().cloned().map(JsValue::from), cx);
    array.set_integrity_level(IntegrityLevel::Frozen, cx)?;
    Ok(array.into())
}

#[derive(Trace, Finalize, JsData)]
struct Subclass<const PROGRESS: bool>;

impl<const P: bool> Class for Subclass<P> {
    const NAME: &'static str = if P { "ProgressEvent" } else { "MessageEvent" };
    const LENGTH: usize = 1;
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn construct(target: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsObject> {
        let event = Event::construct(target, args, cx)?;
        let dict = args.get_or_undefined(1).as_object();
        let get = |key: &str, cx: &mut Context| match &dict {
            Some(o) => o.get(JsString::from(key), cx),
            None => Ok(JsValue::undefined()),
        };
        let values = if P {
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
                ports(&list, cx)?,
                JsValue::null(),
            ]
        };
        event.downcast_mut::<Event>().unwrap().fields = Some(Fields {
            progress: P,
            values,
        });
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
        let keys: &[&str] = if P {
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
                        .filter(|f| f.progress == P)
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

fn create<const P: bool>(name: &str, values: Vec<JsValue>, cx: &mut Context) -> JsResult<JsObject> {
    let mut e = Event::new(JsString::from(name), cx);
    e.fields = Some(Fields {
        progress: P,
        values,
    });
    let obj = Event::from_data(e, cx)?;
    obj.set_prototype(Some(
        cx.get_global_class::<Subclass<P>>().unwrap().prototype(),
    ));
    Ok(obj)
}
pub(super) fn message(data: JsValue, list: &[JsObject], cx: &mut Context) -> JsResult<JsObject> {
    create::<false>(
        "message",
        vec![
            data,
            js_string!().into(),
            js_string!().into(),
            JsValue::null(),
            ports(list, cx)?,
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
    create::<true>(
        name,
        vec![
            total.is_some().into(),
            loaded.into(),
            total.unwrap_or_default().into(),
        ],
        cx,
    )
}
fn register<const P: bool>(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Subclass<P>>()?;
    let class = cx.get_global_class::<Subclass<P>>().unwrap();
    let base = cx.get_global_class::<Event>().unwrap();
    class.prototype().set_prototype(Some(base.prototype()));
    class.constructor().set_prototype(Some(base.constructor()));
    Ok(())
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    register::<true>(cx)?;
    register::<false>(cx)
}
