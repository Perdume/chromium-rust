// BaseRenderingContext2D::DrawTextInternal and TextMetrics::Update.
// See upstream/NOTICES for the source mapping and bundled typefaces.
mod layout;
pub(in crate::events::dom) mod style;
use super::*;
use layout::Layout;
pub(super) use style::Style;

const KEYS: [&str; 12] = [
    "width",
    "actualBoundingBoxLeft",
    "actualBoundingBoxRight",
    "fontBoundingBoxAscent",
    "fontBoundingBoxDescent",
    "actualBoundingBoxAscent",
    "actualBoundingBoxDescent",
    "emHeightAscent",
    "emHeightDescent",
    "hangingBaseline",
    "alphabeticBaseline",
    "ideographicBaseline",
];
#[derive(JsData, Trace, Finalize)]
pub(super) struct TextMetrics([f32; 12]);
impl Class for TextMetrics {
    const NAME: &'static str = "TextMetrics";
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
        for (i, key) in KEYS.into_iter().enumerate() {
            let get = FunctionObjectBuilder::new(
                class.context().realm(),
                NativeFunction::from_copy_closure(move |t, _, _| {
                    let value = t
                        .as_object()
                        .and_then(|o| o.downcast_ref::<Self>().map(|m| m.0[i]))
                        .ok_or_else(|| invalid("Expected TextMetrics"))?;
                    Ok(f64::from(value).into())
                }),
            )
            .build();
            class.accessor(JsString::from(key), Some(get), None, ACCESS);
        }
        Ok(())
    }
}
fn align(kind: &str, rtl: bool, width: f32) -> f32 {
    match kind {
        "center" => width / 2.,
        "right" => width,
        "start" if rtl => width,
        "end" if !rtl => width,
        _ => 0.,
    }
}
impl TextMetrics {
    fn new(layout: &Layout, dx: f32, dy: f32) -> Self {
        let [l, t, r, b] = layout.bounds.unwrap_or_default();
        let h = &layout.heights;
        Self([
            layout.width,
            dx - l,
            r - dx,
            h.ascent - dy,
            h.descent + dy,
            -t - dy,
            b + dy,
            h.em_ascent - dy,
            h.em_descent + dy,
            h.baseline("hanging") - dy,
            h.baseline("alphabetic") - dy,
            h.baseline("ideographic") - dy,
        ])
    }
}
pub(super) fn invoke(
    name: &str,
    obj: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    let draw = name != "measureText";
    if draw && args.len() < 3 {
        return Err(invalid("Not enough arguments"));
    }
    let text = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
    let ([x, y], limit) = if draw {
        let coords = numbers::<2>(&args[1..], cx)?;
        let limit = if args.len() > 3 {
            args[3].to_number(cx)?
        } else {
            f64::MAX
        };
        if limit <= 0. || !limit.is_finite() || !coords.iter().all(|n| n.is_finite()) {
            return Ok(JsValue::undefined());
        }
        (coords, limit)
    } else {
        ([0.; 2], f64::MAX)
    };
    // Coercions above may have resized the canvas or changed its font.
    let (style, rtl) = {
        let state = obj.downcast_ref::<Context2D>().unwrap();
        let style = state.paint.text.clone();
        let rtl = style.rtl(&state.canvas);
        (style, rtl)
    };
    if text.len() > if draw { 16384 } else { 262144 } {
        return Err(JsNativeError::range()
            .with_message("Canvas text budget exceeded")
            .into());
    }
    let fonts = fonts::resolve(&style.request(), &text, cx)?;
    let layout = Layout::new(&text, &style, rtl, draw, &fonts)
        .ok_or_else(|| invalid("Unable to shape Canvas text"))?;
    let dx = align(style.align, rtl, layout.width);
    let dy = layout.heights.baseline(style.baseline);
    if !draw {
        return Ok(TextMetrics::from_data(TextMetrics::new(&layout, dx, dy), cx)?.into());
    }
    let scale = if f64::from(layout.width) > limit {
        limit / f64::from(layout.width)
    } else {
        1.
    };
    let placement = [
        scale,
        0.,
        0.,
        1.,
        x - f64::from(dx) * scale,
        y + f64::from(dy),
    ];
    path::text(obj, layout.path, name == "strokeText", placement, cx)
}

#[test]
#[ignore = "requires upstream/compare-text.sh"]
fn blink_metrics() {
    use layout::Heights;
    let data = std::fs::read(std::env::var("BLINK_TEXT_VECTORS").unwrap()).unwrap();
    assert_eq!(data.len(), 60000 * 28);
    for (i, row) in data.as_chunks::<28>().0.iter().enumerate() {
        let [em_ascent, em_descent, ascent, descent, width, dx, dy] =
            std::array::from_fn(|j| f32::from_ne_bytes(row[j * 4..][..4].try_into().unwrap()));
        let h = Heights {
            em_ascent,
            em_descent,
            ascent,
            descent,
            ..Default::default()
        };
        let baseline = [
            "top",
            "hanging",
            "middle",
            "alphabetic",
            "ideographic",
            "bottom",
        ][i % 6];
        let alignment = ["start", "end", "left", "right", "center"][i / 6 % 5];
        assert_eq!(align(alignment, i / 30 % 2 == 1, width), dx, "{i}");
        assert_eq!(h.baseline(baseline), dy, "{i}");
    }
    println!("60000 matching Blink Canvas alignment and baseline vectors");
}
