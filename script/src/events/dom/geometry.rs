// Blink geometry/DOMRectReadOnly, DOMRect and DOMRectList. Geometry reads
// return independent snapshots. Negative dimensions reverse the edges.
use super::*;
use indexed::Indexed;

const FIELDS: [&str; 8] = [
    "x", "y", "width", "height", "top", "right", "bottom", "left",
];
#[derive(Trace, Finalize, JsData)]
struct Rect {
    values: [f64; 4],
    mutable: bool,
}

fn edges([x, y, w, h]: [f64; 4]) -> [f64; 8] {
    // geometry_util::NanSafeMin/Max propagate either NaN and preserve
    // the first operand on ties (in particular, signed zero).
    let pair = |a: f64, b: f64| {
        if a.is_nan() || b.is_nan() {
            [f64::NAN; 2]
        } else if a < b {
            [a, b]
        } else if b < a {
            [b, a]
        } else {
            [a, a]
        }
    };
    let [left, right] = pair(x, x + w);
    let [top, bottom] = pair(y, y + h);
    [x, y, w, h, top, right, bottom, left]
}

struct Protos {
    rect: JsObject,
    readonly: JsObject,
    list: JsObject,
}
fn rectangle(
    values: [f64; 4],
    mutable: bool,
    custom: Option<JsObject>,
    cx: &mut Context,
) -> JsObject {
    let protos = cx.get_data::<Protos>().unwrap();
    let proto = custom.unwrap_or_else(|| {
        if mutable {
            protos.rect.clone()
        } else {
            protos.readonly.clone()
        }
    });
    ObjectInitializer::with_native_data_and_proto(Rect { values, mutable }, proto, cx).build()
}
fn number(v: &JsValue, cx: &mut Context) -> JsResult<f64> {
    if v.is_undefined() {
        Ok(0.)
    } else {
        v.to_number(cx)
    }
}
fn receiver(this: &JsValue, mutable: bool) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| {
            o.downcast_ref::<Rect>()
                .is_some_and(|r| !mutable || r.mutable)
        })
        .ok_or_else(|| invalid("Expected DOMRect"))
}

fn constructor(
    mutable: bool,
    parent: Option<(JsObject, JsObject)>,
    cx: &mut Context,
) -> JsResult<(JsObject, JsObject)> {
    let name = if mutable {
        "DOMRect"
    } else {
        "DOMRectReadOnly"
    };
    let mut b = ConstructorBuilder::new(
        cx,
        NativeFunction::from_copy_closure(move |target, args, cx| {
            let new_target = target.as_object().ok_or_else(|| invalid("Expected new"))?;
            let custom = new_target.get(js_string!("prototype"), cx)?.as_object();
            let mut values = [0.; 4];
            for (slot, arg) in values.iter_mut().zip(args) {
                *slot = number(arg, cx)?;
            }
            Ok(rectangle(values, mutable, custom, cx).into())
        }),
    );
    if let Some((proto, ctor)) = parent {
        b.inherit(proto).custom_prototype(ctor);
    }
    b.name(name)
        .length(0)
        .property(
            boa_engine::JsSymbol::to_string_tag(),
            JsString::from(name),
            Attribute::CONFIGURABLE,
        )
        .static_method(
            NativeFunction::from_copy_closure(move |_, args, cx| {
                let other = args.get_or_undefined(0);
                let mut values = [0.; 4];
                if !other.is_null_or_undefined() {
                    let obj = other
                        .as_object()
                        .ok_or_else(|| invalid("Expected DOMRectInit"))?;
                    // Web IDL dictionaries are converted in lexicographic order.
                    for i in [3, 2, 0, 1] {
                        let v = obj.get(JsString::from(FIELDS[i]), cx)?;
                        values[i] = number(&v, cx)?;
                    }
                }
                Ok(rectangle(values, mutable, None, cx).into())
            }),
            js_string!("fromRect"),
            0,
        );
    if !mutable {
        b.method(
            NativeFunction::from_fn_ptr(|this, _, cx| {
                let o = receiver(this, false)?;
                let values = edges(o.downcast_ref::<Rect>().unwrap().values);
                let mut out = ObjectInitializer::new(cx);
                for (key, v) in FIELDS.iter().zip(values) {
                    out.property(JsString::from(*key), v, Attribute::all());
                }
                Ok(out.build().into())
            }),
            js_string!("toJSON"),
            0,
        );
    }
    for (i, key) in FIELDS.iter().take(if mutable { 4 } else { 8 }).enumerate() {
        let get = FunctionObjectBuilder::new(
            b.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, _| {
                let o = receiver(this, mutable)?;
                let values = o.downcast_ref::<Rect>().unwrap().values;
                Ok(edges(values)[i].into())
            }),
        )
        .name(format!("get {key}"))
        .build();
        let set = mutable.then(|| {
            FunctionObjectBuilder::new(
                b.context().realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let o = receiver(this, true)?;
                    let value = args.get_or_undefined(0).to_number(cx)?;
                    o.downcast_mut::<Rect>().unwrap().values[i] = value;
                    Ok(JsValue::undefined())
                }),
            )
            .length(1)
            .name(format!("set {key}"))
            .build()
        });
        b.accessor(
            JsString::from(*key),
            Some(get),
            set,
            Attribute::CONFIGURABLE | Attribute::ENUMERABLE,
        );
    }
    let class = b.build();
    cx.register_global_property(
        JsString::from(name),
        class.constructor(),
        Attribute::WRITABLE | Attribute::CONFIGURABLE,
    )?;
    Ok((class.prototype(), class.constructor()))
}

#[derive(Trace, Finalize, JsData)]
struct List(Vec<JsObject>);
impl Indexed for List {
    fn index(t: &JsObject, i: usize, _: &mut Context) -> Option<JsValue> {
        t.downcast_ref::<Self>()
            .unwrap()
            .0
            .get(i)
            .cloned()
            .map(Into::into)
    }
    fn keys(t: &JsObject) -> (usize, Vec<JsString>) {
        (t.downcast_ref::<Self>().unwrap().0.len(), vec![])
    }
}

pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    let base = constructor(false, None, cx)?;
    let (rect, _) = constructor(true, Some(base.clone()), cx)?;
    let proto = cx.intrinsics().constructors().object().prototype();
    let list = prototype("DOMRectList", 255, &proto, cx)?;
    let len = FunctionObjectBuilder::new(
        cx.realm(),
        NativeFunction::from_fn_ptr(|this, _, cx| {
            let t = indexed::target::<List>(this, cx)?;
            Ok(List::keys(&t).0.into())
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
            let t = indexed::target::<List>(this, cx)?;
            let i = required(args, 0)?.to_u32(cx)? as usize;
            Ok(List::index(&t, i, cx).unwrap_or_else(JsValue::null))
        }),
    )
    .name("item")
    .length(1)
    .build();
    list.create_data_property_or_throw(js_string!("item"), item, cx)?;
    let iter = boa_engine::JsSymbol::iterator();
    let values = cx
        .intrinsics()
        .constructors()
        .array()
        .prototype()
        .get(iter.clone(), cx)?;
    list.create_data_property_or_throw(iter, values, cx)?;
    cx.insert_data(Protos {
        rect,
        readonly: base.0,
        list,
    });
    Ok(())
}

pub(super) fn read(o: &JsObject, key: &str, cx: &mut Context) -> JsResult<JsValue> {
    if kind(o) != 1 {
        return Err(invalid("Expected Element"));
    }
    let result = fonts::measure(Some(o), None, cx)?;
    if key == "getAnimations" {
        return crate::events::animations::list(o, &result, cx);
    }
    answer(key, &result, Some(o), cx)
}

pub(super) fn answer(
    key: &str,
    result: &serde_json::Value,
    element: Option<&JsObject>,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let make = |v: &serde_json::Value, cx: &mut Context| {
        rectangle(
            std::array::from_fn(|i| v[i].as_f64().unwrap_or_default()),
            true,
            None,
            cx,
        )
    };
    match key {
        "getBoundingClientRect" => Ok(make(&result["bounds"], cx).into()),
        "getClientRects" => {
            let rects = result["rects"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| make(v, cx))
                .collect();
            let proto = cx.get_data::<Protos>().unwrap().list.clone();
            let list =
                ObjectInitializer::with_native_data_and_proto(List(rects), proto, cx).build();
            Ok(indexed::wrap::<List>(list, cx)?.into())
        }
        "offsetParent" => {
            let parent = result[key].as_u64().and_then(|id| {
                cx.get_data::<fonts::Host>()?
                    .nodes
                    .try_borrow()
                    .ok()?
                    .get(id as usize)
                    .cloned()
            });
            Ok(nullable(
                parent.map(|p| shadow::retarget(&p, element.unwrap())),
            ))
        }
        _ => Ok(result[key].as_f64().unwrap_or_default().into()),
    }
}

#[test]
#[ignore = "requires upstream/compare-dom-rect.sh"]
fn blink_edges() {
    let file = std::fs::read_to_string(std::env::var("BLINK_DOM_RECT_VECTORS").unwrap()).unwrap();
    assert_eq!(file.lines().count(), 10_000);
    for row in file.lines() {
        let expected = row
            .split_whitespace()
            .map(|s| f64::from_bits(u64::from_str_radix(s, 16).unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(expected.len(), 8);
        let actual = edges(expected[..4].try_into().unwrap());
        for (got, want) in actual.into_iter().zip(expected) {
            if want.is_nan() {
                assert!(got.is_nan(), "{row}");
            } else {
                assert_eq!(got.to_bits(), want.to_bits(), "{row}");
            }
        }
    }
}
