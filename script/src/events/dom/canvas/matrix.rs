// DOMMatrixReadOnly::ValidateAndFixup2D and SetDictionaryMembers.
// 2D affine subset used by Canvas. See upstream/NOTICES.
use super::*;
use paint::IDENTITY;
const KEYS: [&str; 12] = [
    "a", "b", "c", "d", "e", "f", "m11", "m12", "m21", "m22", "m41", "m42",
];
pub(super) fn dictionary(v: &JsValue, cx: &mut Context) -> JsResult<[f64; 6]> {
    if v.is_null() || v.is_undefined() {
        return Ok(IDENTITY);
    }
    let obj = v
        .as_object()
        .ok_or_else(|| invalid("Expected DOMMatrix2DInit"))?;
    // Finish all Web IDL getter calls before checking aliases or
    // borrowing a destination. Getters can themselves update the matrix.
    let mut fields = [None; 12];
    for (slot, key) in fields.iter_mut().zip(KEYS) {
        let field = obj.get(JsString::from(key), cx)?;
        if !field.is_undefined() {
            *slot = Some(field.to_number(cx)?);
        }
    }
    fixup(fields).ok_or_else(|| invalid("Conflicting DOMMatrix2DInit aliases"))
}
pub(super) fn fixup(fields: [Option<f64>; 12]) -> Option<[f64; 6]> {
    let mut out = IDENTITY;
    for i in 0..6 {
        if let (Some(a), Some(b)) = (fields[i], fields[i + 6])
            && a != b
            && !(a.is_nan() && b.is_nan())
        {
            return None;
        }
        out[i] = fields[i + 6].or(fields[i]).unwrap_or(out[i]);
    }
    Some(out)
}
pub(super) fn inverse([a, b, c, d, e, f]: [f64; 6]) -> Option<[f64; 6]> {
    let det = a * d - b * c;
    if det == 0. || !det.is_finite() {
        return None;
    }
    let result = [
        d / det,
        -b / det,
        -c / det,
        a / det,
        (c * f - d * e) / det,
        (b * e - a * f) / det,
    ];
    result.iter().all(|n| n.is_finite()).then_some(result)
}
pub(super) fn multiply([xx, yx, xy, yy, x, y]: [f64; 6], [a, b, c, d, e, f]: [f64; 6]) -> [f64; 6] {
    [
        xx * a + xy * b,
        yx * a + yy * b,
        xx * c + xy * d,
        yx * c + yy * d,
        xx * e + xy * f + x,
        yx * e + yy * f + y,
    ]
}
#[derive(Trace, Finalize, JsData)]
pub(super) struct Matrix([f64; 6]);

pub(super) fn value(m: [f64; 6], cx: &mut Context) -> JsResult<JsValue> {
    Ok(Matrix::from_data(Matrix(m), cx)?.into())
}
fn receiver(v: &JsValue) -> JsResult<JsObject> {
    v.as_object()
        .filter(|o| o.is::<Matrix>())
        .ok_or_else(|| invalid("Expected DOMMatrix"))
}
fn change(name: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let o = receiver(this)?;
    let mut number = |i, default| {
        let v = args.get_or_undefined(i);
        if v.is_undefined() {
            Ok(default)
        } else {
            v.to_number(cx)
        }
    };
    let rhs = match name.trim_end_matches("Self") {
        "translate" => [1., 0., 0., 1., number(0, 0.)?, number(1, 0.)?],
        "scale" => {
            let x = number(0, 1.)?;
            let y = number(1, x)?;
            let z = number(2, 1.)?;
            let ox = number(3, 0.)?;
            let oy = number(4, 0.)?;
            let oz = number(5, 0.)?;
            if z != 1. || oz != 0. {
                return Err(invalid("Expected a 2D scale"));
            }
            [x, 0., 0., y, ox * (1. - x), oy * (1. - y)]
        }
        "rotate" => {
            let angle = number(0, 0.)?;
            let angle = if args.get_or_undefined(1).is_undefined()
                && args.get_or_undefined(2).is_undefined()
            {
                angle
            } else {
                let y = number(1, 0.)?;
                let z = number(2, 0.)?;
                if angle != 0. || y != 0. {
                    return Err(invalid("Expected a 2D rotation"));
                }
                z
            };
            let (s, c) = angle.to_radians().sin_cos();
            [c, s, -s, c, 0., 0.]
        }
        _ => unreachable!(),
    };
    let result = multiply(o.downcast_ref::<Matrix>().unwrap().0, rhs);
    if name.ends_with("Self") {
        o.downcast_mut::<Matrix>().unwrap().0 = result;
        Ok(this.clone())
    } else {
        value(result, cx)
    }
}
impl Class for Matrix {
    const NAME: &'static str = "DOMMatrix";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let arg = args.get_or_undefined(0);
        if arg.is_undefined() {
            return Ok(Self(IDENTITY));
        }
        if let Some(obj) = arg.as_object() {
            let iter = obj.get(JsSymbol::iterator(), cx)?;
            if !iter.is_undefined() && !iter.is_null() {
                let list = crate::sequence::sequence(arg, &iter, cx, |v, cx| v.to_number(cx))?;
                return Ok(Self(
                    list.try_into()
                        .map_err(|_| invalid("Expected six affine coefficients"))?,
                ));
            }
        }
        let text = arg.to_string(cx)?.to_std_string_lossy();
        let s = text.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("none") {
            return Ok(Self(IDENTITY));
        }
        if let Some(raw) = s.strip_prefix("matrix(").and_then(|s| s.strip_suffix(')')) {
            let vals = raw
                .split(',')
                .map(|s| s.trim().parse::<f64>())
                .collect::<Result<Vec<_>, _>>();
            if let Ok(vals) = vals
                && vals.len() == 6
                && vals.iter().all(|n| n.is_finite())
            {
                return Ok(Self(vals.try_into().unwrap()));
            }
        }
        Err(event::exception("SyntaxError", cx)?)
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        for (i, key) in KEYS.into_iter().chain(["is2D", "isIdentity"]).enumerate() {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |this, _, _| {
                    let m = receiver(this)?.downcast_ref::<Matrix>().unwrap().0;
                    Ok(match i {
                        12 => true.into(),
                        13 => (m == IDENTITY).into(),
                        _ => m[i % 6].into(),
                    })
                }),
            )
            .build();
            let set = (i < 12).then(|| {
                FunctionObjectBuilder::new(
                    class.context().realm(),
                    NativeFunction::from_copy_closure(move |this, args, cx| {
                        let obj = receiver(this)?;
                        let n = args.get_or_undefined(0).to_number(cx)?;
                        obj.downcast_mut::<Matrix>().unwrap().0[i % 6] = n;
                        Ok(JsValue::undefined())
                    }),
                )
                .length(1)
                .build()
            });
            class.accessor(JsString::from(key), Some(get), set, ACCESS);
        }
        for name in [
            "translate",
            "translateSelf",
            "scale",
            "scaleSelf",
            "rotate",
            "rotateSelf",
        ] {
            class.method(
                JsString::from(name),
                0,
                NativeFunction::from_copy_closure(move |t, a, c| change(name, t, a, c)),
            );
        }
        Ok(())
    }
}
