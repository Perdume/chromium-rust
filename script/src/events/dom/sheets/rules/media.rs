// Blink MediaList, with the same CSS tokenization and normalization as
// matchMedia(). Do not split serialized strings on commas inside features.
use super::*;
#[derive(Trace, Finalize, JsData)]
struct List(JsObject);

pub(super) fn parse(text: &str, cx: &Context) -> Vec<String> {
    crate::media::screen(cx).evaluate_list(text).1
}
fn owner(this: &JsValue, cx: &mut Context) -> JsResult<JsObject> {
    Ok(indexed::target::<List>(this, cx)?
        .downcast_ref::<List>()
        .unwrap()
        .0
        .clone())
}
impl Indexed for List {
    fn index(t: &JsObject, i: usize, _: &mut Context) -> Option<JsValue> {
        view(&t.downcast_ref::<Self>().unwrap().0, |e| {
            e.media.get(i).map(|s| JsString::from(s.as_str()).into())
        })
    }
    fn keys(t: &JsObject) -> (usize, Vec<JsString>) {
        (
            view(&t.downcast_ref::<Self>().unwrap().0, |e| e.media.len()),
            vec![],
        )
    }
}
pub(super) fn list(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if let Some(list) = view(o, |e| e.media_list.clone()) {
        return Ok(list.into());
    }
    let proto = cx.get_data::<Classes>().unwrap().media_list.clone();
    let target = ObjectInitializer::with_native_data_and_proto(List(o.clone()), proto, cx).build();
    let list = indexed::wrap::<List>(target, cx)?;
    edit(o, |e| e.media_list = Some(list.clone()));
    Ok(list.into())
}
fn commit(o: &JsObject, items: Vec<String>, cx: &Context) {
    edit(o, |e| {
        e.media = items;
        if e.kind == 4 {
            e.head = format!("@media {}", e.media.join(", "));
        }
    });
    dirty(o, cx);
}
pub(super) fn set(o: &JsObject, v: &JsValue, cx: &mut Context) -> JsResult<()> {
    let text = if v.is_null() {
        String::new()
    } else {
        v.to_string(cx)?.to_std_string_lossy()
    };
    commit(o, parse(&text, cx), cx);
    Ok(())
}
fn text(this: &JsValue, _: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    Ok(JsString::from(view(&owner(this, cx)?, |e| e.media.join(", "))).into())
}
pub(super) fn install(base: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    let proto = prototype("MediaList", 255, base, cx)?;
    super::super::list_bindings::<List>(&proto, cx)?;
    let get = FunctionObjectBuilder::new(cx.realm(), NativeFunction::from_fn_ptr(text))
        .name("toString")
        .build();
    let set = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|this, args, cx| {
            set(&owner(this, cx)?, args.get_or_undefined(0), cx)?;
            Ok(JsValue::undefined())
        }),
    )
    .length(1)
    .build();
    proto.create_data_property_or_throw(js_string!("toString"), get.clone(), cx)?;
    proto.define_property_or_throw(
        js_string!("mediaText"),
        PropertyDescriptor::builder()
            .get(get)
            .set(set)
            .configurable(true)
            .enumerable(true),
        cx,
    )?;
    for name in ["appendMedium", "deleteMedium"] {
        let f = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure(move |this, args, cx| {
                let o = owner(this, cx)?;
                let input = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
                let parsed = parse(&input, cx);
                if let [query] = parsed.as_slice() {
                    let mut items = view(&o, |e| e.media.clone());
                    if name == "appendMedium" {
                        if items.contains(query) {
                            return Ok(JsValue::undefined());
                        }
                        items.push(query.clone());
                    } else {
                        let size = items.len();
                        items.retain(|s| s != query);
                        if items.len() == size {
                            return Err(event::exception("NotFoundError", cx)?);
                        }
                    }
                    commit(&o, items, cx);
                }
                Ok(JsValue::undefined())
            }),
        )
        .name(name)
        .length(1)
        .build();
        proto.create_data_property_or_throw(JsString::from(name), f, cx)?;
    }
    Ok(proto)
}
