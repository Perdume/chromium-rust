// CanvasPattern::ParseRepetitionType, ImagePattern::CreateShader and
// Canvas2DRecorderContext::createPattern. See upstream/NOTICES.
use super::*;
use image::Rgba;
use std::rc::Rc;

pub(super) fn repeat_mode(text: &str) -> Option<[bool; 2]> {
    match text {
        "" | "repeat" => Some([true, true]),
        "repeat-x" => Some([true, false]),
        "repeat-y" => Some([false, true]),
        "no-repeat" => Some([false, false]),
        _ => None,
    }
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct Pattern {
    #[unsafe_ignore_trace]
    image: Rc<RgbaImage>,
    repeat: [bool; 2],
    transform: [f64; 6],
}
pub(super) fn create(args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let source = image_source(args)?;
    let repetition = required(args, 1)?;
    let text = if repetition.is_null() {
        String::new()
    } else {
        repetition.to_string(cx)?.to_std_string_lossy()
    };
    // Blink converts the source after Web IDL string conversion and
    // before parsing the repetition keyword.
    if offscreen::is_offscreen(&source) {
        offscreen::attached(&source, cx)?;
    }
    if (is_canvas(&source) || offscreen::is_offscreen(&source))
        && (dimension(&source, "width") == 0 || dimension(&source, "height") == 0)
        || source
            .downcast_ref::<bitmap::Bitmap>()
            .is_some_and(|b| b.0.is_none())
    {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    let Some(repeat) = repeat_mode(&text) else {
        return Err(event::exception("SyntaxError", cx)?);
    };
    if pictures::is_image(&source) && pictures::unavailable(&source) {
        return Ok(JsValue::null());
    }
    // Do not retain the source DOM object. A writable canvas is copied,
    // immutable decoded bytes remain alive after ImageBitmap.close().
    let image = bitmap::snapshot(&source, cx)?;
    Ok(Pattern::from_data(
        Pattern {
            image,
            repeat,
            transform: paint::IDENTITY,
        },
        cx,
    )?
    .into())
}
impl Class for Pattern {
    const NAME: &'static str = "CanvasPattern";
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
        class.method(
            js_string!("setTransform"),
            0,
            NativeFunction::from_fn_ptr(|this, args, cx| {
                let o = this
                    .as_object()
                    .filter(|o| o.is::<Pattern>())
                    .ok_or_else(|| invalid("Expected CanvasPattern"))?;
                let transform = matrix::dictionary(args.get_or_undefined(0), cx)?;
                o.downcast_mut::<Pattern>().unwrap().transform = transform;
                Ok(JsValue::undefined())
            }),
        );
        Ok(())
    }
}
pub(super) struct Tile {
    image: Rc<RgbaImage>,
    repeat: [bool; 2],
    inverse: Option<[f64; 6]>,
    smooth: bool,
}
impl Pattern {
    pub(super) fn prepare(&self, smooth: bool) -> Tile {
        Tile {
            image: self.image.clone(),
            repeat: self.repeat,
            inverse: matrix::inverse(self.transform),
            smooth,
        }
    }
}
fn index(x: f64, size: u32, repeat: bool) -> Option<u32> {
    let n = f64::from(size);
    let x = if repeat { x.rem_euclid(n) } else { x };
    (0.0..n).contains(&x).then_some(x as u32)
}
impl Tile {
    pub(super) fn sample(&self, u: f64, v: f64) -> Rgba<u8> {
        let Some([a, b, c, d, e, f]) = self.inverse else {
            return Rgba([0; 4]);
        };
        let (x, y) = (a * u + c * v + e, b * u + d * v + f);
        let at = |x, y| match (
            index(x, self.image.width(), self.repeat[0]),
            index(y, self.image.height(), self.repeat[1]),
        ) {
            (Some(i), Some(j)) => *self.image.get_pixel(i, j),
            _ => Rgba([0; 4]),
        };
        if self.smooth {
            draw::interpolate(x - 0.5, y - 0.5, at)
        } else {
            at(x.floor(), y.floor())
        }
    }
}
