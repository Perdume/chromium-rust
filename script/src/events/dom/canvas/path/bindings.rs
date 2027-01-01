// Web IDL conversion is complete before a path or context is borrowed.
// Converters may invoke getters that draw or resize the same canvas.
use super::*;

pub(super) const METHODS: [(&str, usize); 10] = [
    ("moveTo", 2),
    ("lineTo", 2),
    ("rect", 4),
    ("roundRect", 4),
    ("arc", 5),
    ("arcTo", 5),
    ("ellipse", 7),
    ("closePath", 0),
    ("quadraticCurveTo", 4),
    ("bezierCurveTo", 6),
];

#[derive(Trace, Finalize, JsData)]
pub(in crate::events::dom::canvas) struct DomPoint(#[unsafe_ignore_trace] [f64; 4]);
impl Class for DomPoint {
    const NAME: &'static str = "DOMPoint";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let mut out = [0., 0., 0., 1.];
        for (slot, v) in out.iter_mut().zip(args) {
            if !v.is_undefined() {
                *slot = v.to_number(cx)?;
            }
        }
        Ok(Self(out))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        for (i, key) in ["x", "y", "z", "w"].into_iter().enumerate() {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let o = this
                        .as_object()
                        .ok_or_else(|| invalid("Expected DOMPoint"))?;
                    let v = o
                        .downcast_ref::<DomPoint>()
                        .ok_or_else(|| invalid("Expected DOMPoint"))?
                        .0[i];
                    Ok(v.into())
                }),
            )
            .build();
            let set = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let o = this
                        .as_object()
                        .filter(|o| o.is::<DomPoint>())
                        .ok_or_else(|| invalid("Expected DOMPoint"))?;
                    let v = args.get_or_undefined(0).to_number(cx)?;
                    o.downcast_mut::<DomPoint>().unwrap().0[i] = v;
                    Ok(JsValue::undefined())
                }),
            )
            .length(1)
            .build();
            class.accessor(JsString::from(key), Some(get), Some(set), ACCESS);
        }
        Ok(())
    }
}
#[derive(Trace, Finalize, JsData)]
pub(in crate::events::dom::canvas) struct Path2D(#[unsafe_ignore_trace] pub(super) Path);
fn object(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Path2D>())
        .ok_or_else(|| invalid("Expected Path2D"))
}
impl Class for Path2D {
    const NAME: &'static str = "Path2D";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let arg = args.get_or_undefined(0);
        if arg.is_undefined() {
            return Ok(Self(Path::default()));
        }
        if let Ok(obj) = object(arg) {
            return Ok(Self(obj.downcast_ref::<Path2D>().unwrap().0.clone()));
        }
        Ok(Self(Path::svg(&arg.to_string(cx)?.to_std_string_lossy())))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        for (name, len) in METHODS {
            class.method(
                JsString::from(name),
                len,
                NativeFunction::from_copy_closure(move |this, args, cx| {
                    let o = object(this)?;
                    if let Some(cmd) = command(name, args, cx)? {
                        o.downcast_mut::<Path2D>()
                            .unwrap()
                            .0
                            .apply(cmd, paint::IDENTITY);
                    }
                    Ok(JsValue::undefined())
                }),
            );
        }
        class.method(
            js_string!("addPath"),
            1,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let dest = object(this)?;
                let src = object(required(args, 0)?)?;
                let m = matrix::dictionary(args.get_or_undefined(1), cx)?;
                if m.iter().all(|x| x.is_finite()) {
                    let snapshot = src.downcast_ref::<Path2D>().unwrap().0.clone();
                    dest.downcast_mut::<Path2D>()
                        .unwrap()
                        .0
                        .append(&snapshot, m);
                }
                Ok(JsValue::undefined())
            }),
        );
        Ok(())
    }
}
fn radius(v: &JsValue, cx: &mut Context) -> JsResult<Point> {
    if let Some(o) = v.as_object() {
        let mut out = [1., 0., 0., 0.];
        for (key, slot) in ["w", "x", "y", "z"].into_iter().zip(&mut out) {
            let v = o.get(JsString::from(key), cx)?;
            if !v.is_undefined() {
                *slot = v.to_number(cx)?
            }
        }
        Ok([out[1], out[2]])
    } else {
        Ok([v.to_number(cx)?; 2])
    }
}
fn rounded(args: &[JsValue], cx: &mut Context) -> JsResult<Option<Command>> {
    let xywh = numbers::<4>(args, cx)?;
    let v = args.get_or_undefined(4);
    let mut radii = if v.is_undefined() {
        vec![[0.; 2]]
    } else if let Some(o) = v.as_object()
        && let iter = o.get(JsSymbol::iterator(), cx)?
        && !iter.is_null_or_undefined()
    {
        crate::sequence::sequence(v, &iter, cx, radius)?
    } else {
        vec![radius(v, cx)?]
    };
    if !(1..=4).contains(&radii.len()) {
        return Err(JsNativeError::range()
            .with_message("Expected one through four radii")
            .into());
    }
    if !xywh.iter().all(|v| v.is_finite()) {
        return Ok(None);
    }
    for pair in &mut radii {
        if !pair.iter().all(|v| v.is_finite()) {
            return Ok(None);
        }
        *pair = pair.map(scalar);
        if pair.iter().any(|&v| v < 0.) {
            return Err(JsNativeError::range()
                .with_message("Negative corner radius")
                .into());
        }
    }
    let corners = match radii[..] {
        [a] => [a; 4],
        [a, b] => [a, b, a, b],
        [a, b, c] => [a, b, c, b],
        [a, b, c, d] => [a, b, c, d],
        _ => unreachable!(),
    };
    Ok(Some(Command::Rounded(xywh.map(scalar), corners)))
}
pub(super) fn command(name: &str, args: &[JsValue], cx: &mut Context) -> JsResult<Option<Command>> {
    if name == "roundRect" {
        return rounded(args, cx);
    }
    let count = METHODS.iter().find(|m| m.0 == name).map_or(0, |m| m.1);
    if args.len() < count {
        return Err(invalid("Not enough path arguments"));
    }
    let mut values = [0.; 7];
    for (slot, v) in values[..count].iter_mut().zip(args) {
        *slot = v.to_number(cx)?;
    }
    if !values.iter().all(|x| x.is_finite()) {
        return Ok(None);
    }
    let [a, b, c, d, e, f, g] = values.map(scalar);
    let ccw = args.get_or_undefined(count).to_boolean();
    if (name == "arcTo" && e < 0.)
        || (name == "arc" && c < 0.)
        || (name == "ellipse" && (c < 0. || d < 0.))
    {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    Ok(Some(match name {
        "beginPath" => Command::Begin,
        "closePath" => Command::Close,
        "moveTo" => Command::Move([a, b]),
        "lineTo" => Command::Line([a, b]),
        "rect" => Command::Rect([a, b, c, d]),
        "quadraticCurveTo" => Command::Quad([a, b, c, d]),
        "bezierCurveTo" => Command::Cubic([a, b, c, d, e, f]),
        "arcTo" => Command::ArcTo([a, b, c, d, e]),
        "arc" => Command::Ellipse([a, b, c, c, 0., d, e], ccw),
        "ellipse" => Command::Ellipse([a, b, c, d, e, f, g], ccw),
        _ => unreachable!(),
    }))
}

pub(super) fn dash(
    name: &str,
    obj: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    if name == "getLineDash" {
        let values = obj.downcast_ref::<Context2D>().unwrap().paint.dash.clone();
        return Ok(boa_engine::object::builtins::JsArray::from_iter(
            values.iter().copied().map(JsValue::from),
            cx,
        )
        .into());
    }
    let input = required(args, 0)?;
    let iter = input
        .as_object()
        .ok_or_else(|| invalid("Expected a sequence"))?
        .get(JsSymbol::iterator(), cx)?;
    let mut values = crate::sequence::sequence(input, &iter, cx, |n, cx| n.to_number(cx))?;
    if values.iter().all(|&x| x.is_finite() && x >= 0.) {
        if values.len() % 2 == 1 {
            values.extend_from_within(..);
        }
        obj.downcast_mut::<Context2D>().unwrap().paint.dash = values.into();
    }
    Ok(JsValue::undefined())
}
