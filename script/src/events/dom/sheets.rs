// Blink StyleSheetList and HTMLStyleElement. Expose connected inline
// sheets in tree order. Constructed sheets belong to their adopters only.
pub(super) mod adoption;
pub(super) mod rules;
use super::*;
use indexed::Indexed;

#[derive(Trace, Finalize, JsData)]
struct List(JsObject);

fn eligible(o: &JsObject) -> bool {
    select::tag(o, "STYLE")
        && attr(o, "type").is_none_or(|s| {
            s.is_empty() || s.to_std_string_lossy().eq_ignore_ascii_case("text/css")
        })
}
fn items(scope: &JsObject) -> impl Iterator<Item = JsObject> {
    let active = shadow::connected(scope);
    descendants(scope).filter(move |n| active && eligible(n))
}
pub(super) fn sheet(o: &JsObject, cx: &mut Context) -> JsValue {
    if !eligible(o) || !shadow::connected(o) {
        return JsValue::null();
    }
    if let Some(v) = get(o, |n| n.sheet.clone()) {
        return v.into();
    }
    let media = attr(o, "media").unwrap_or_default().to_std_string_lossy();
    let sheet = rules::create(Some(o.clone()), media, false, cx);
    update(o, |n| n.sheet = Some(sheet.clone()));
    sheet.into()
}
impl Indexed for List {
    fn index(target: &JsObject, i: usize, cx: &mut Context) -> Option<JsValue> {
        let node = items(&target.downcast_ref::<List>().unwrap().0).nth(i)?;
        Some(sheet(&node, cx))
    }
    fn keys(target: &JsObject) -> (usize, Vec<JsString>) {
        (
            items(&target.downcast_ref::<List>().unwrap().0).count(),
            vec![],
        )
    }
}
pub(super) fn list(o: &JsObject, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) != 9 && shadow::host(o).is_none() {
        return Err(invalid("Expected Document or ShadowRoot"));
    }
    if let Some(v) = get(o, |n| n.sheet.clone()) {
        return Ok(v.into());
    }
    let proto = cx
        .get_data::<State>()
        .unwrap()
        .prototypes
        .sheet_list
        .clone();
    let target = ObjectInitializer::with_native_data_and_proto(List(o.clone()), proto, cx).build();
    let list = indexed::wrap::<List>(target, cx)?;
    update(o, |n| n.sheet = Some(list.clone()));
    Ok(list.into())
}
pub(super) fn install(cx: &mut Context) -> JsResult<(JsObject, JsObject)> {
    let base = cx.intrinsics().constructors().object().prototype();
    let sheet = prototype("StyleSheet", 255, &base, cx)?;
    let css = prototype("CSSStyleSheet", 255, &sheet, cx)?;
    let list = prototype("StyleSheetList", 255, &base, cx)?;
    list_bindings::<List>(&list, cx)?;
    rules::install(&sheet, &css, &base, cx)?;
    Ok((css, list))
}
fn list_bindings<T: Indexed>(list: &JsObject, cx: &mut Context) -> JsResult<()> {
    let len = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|this, _, cx| {
            let target = indexed::target::<T>(this, cx)?;
            Ok(T::keys(&target).0.into())
        }),
    )
    .build();
    list.define_property_or_throw(
        js_string!("length"),
        PropertyDescriptor::builder()
            .get(len)
            .configurable(true)
            .enumerable(true),
        cx,
    )?;
    let item = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|this, args, cx| {
            let target = indexed::target::<T>(this, cx)?;
            let i = required(args, 0)?.to_u32(cx)? as usize;
            Ok(T::index(&target, i, cx).unwrap_or_else(JsValue::null))
        }),
    )
    .name("item")
    .length(1)
    .build();
    list.create_data_property_or_throw(js_string!("item"), item, cx)?;
    let iterator = boa_engine::JsSymbol::iterator();
    let values = cx
        .intrinsics()
        .constructors()
        .array()
        .prototype()
        .get(iterator.clone(), cx)?;
    list.create_data_property_or_throw(iterator, values, cx)?;
    Ok(())
}
