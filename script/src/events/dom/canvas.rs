// HTMLCanvasElement and the ImageData methods of BaseRenderingContext2D.
// See upstream/NOTICES. Surfaces are created lazily and reset on resize.
use super::*;
use bitmap::{
    ImageData,
    pixels::{self, Rect},
};
use boa_engine::JsSymbol;
use image::{RgbaImage, imageops};

#[derive(JsData, Trace, Finalize)]
struct Context2D {
    canvas: JsObject,
    #[unsafe_ignore_trace]
    pixels: Option<RgbaImage>,
    fill: [u8; 4],
    dirty: bool,
}
pub(in crate::events) fn is_canvas(o: &JsObject) -> bool {
    o.downcast_ref::<Target>().is_some_and(|t| {
        t.dom
            .as_ref()
            .is_some_and(|n| n.kind == 1 && n.name == "CANVAS")
    })
}
pub(super) fn dimension(o: &JsObject, key: &str) -> u32 {
    attr(o, key)
        .and_then(|s| {
            let s = s.to_std_string_lossy();
            let s = s.trim_start_matches([' ', '\t', '\n', '\r', '\u{c}']);
            let s = s.strip_prefix('+').unwrap_or(s);
            let len = s.bytes().take_while(u8::is_ascii_digit).count();
            s[..len].parse::<i32>().ok().map(|v| v as u32)
        })
        .unwrap_or(if key == "width" { 300 } else { 150 })
}
pub(super) fn reset(o: &JsObject) {
    if let Some(context) = get(o, |n| n.context_2d.clone()) {
        let mut state = context.downcast_mut::<Context2D>().unwrap();
        state.pixels = None;
        state.fill = [0, 0, 0, 255];
        state.dirty = true;
    }
}
pub(super) fn context(o: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    if !is_canvas(o) {
        return Err(invalid("Expected HTMLCanvasElement"));
    }
    if required(args, 0)?.to_string(cx)? != "2d" {
        return Ok(JsValue::null());
    }
    if let Some(context) = get(o, |n| n.context_2d.clone()) {
        return Ok(context.into());
    }
    let context = Context2D::from_data(
        Context2D {
            canvas: o.clone(),
            pixels: None,
            fill: [0, 0, 0, 255],
            dirty: false,
        },
        cx,
    )?;
    update(o, |n| n.context_2d = Some(context.clone()));
    Ok(context.into())
}
fn dimensions(node: &JsObject, cx: &mut Context) -> JsResult<(u32, u32)> {
    let (w, h) = (dimension(node, "width"), dimension(node, "height"));
    if !pixels::fits(w, h) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    Ok((w, h))
}

pub(in crate::events) fn snapshot(node: &JsObject, cx: &mut Context) -> JsResult<RgbaImage> {
    let (w, h) = dimensions(node, cx)?;
    if let Some(obj) = get(node, |n| n.context_2d.clone())
        && let Some(image) = &obj.downcast_ref::<Context2D>().unwrap().pixels
    {
        return Ok(image.clone());
    }
    Ok(RgbaImage::new(w, h))
}
// Send each changed backing store once. Do not expose it as a DOM attribute.
pub(super) fn frame(o: &JsObject, remaining: &mut usize) -> JsResult<Option<serde_json::Value>> {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let Some(context) = get(o, |n| n.context_2d.clone()) else {
        return Ok(None);
    };
    let mut state = context.downcast_mut::<Context2D>().unwrap();
    if !state.dirty {
        return Ok(None);
    }
    let frame = if let Some(image) = &state.pixels {
        *remaining = remaining
            .checked_sub(image.as_raw().len())
            .ok_or_else(|| invalid("Canvas frame budget exceeded"))?;
        serde_json::json!([
            image.width(),
            image.height(),
            BASE64_STANDARD.encode(image.as_raw())
        ])
    } else {
        serde_json::Value::Null
    };
    state.dirty = false;
    Ok(Some(frame))
}

fn fill_style(this: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let [r, g, b, a] = receiver(this)?.downcast_ref::<Context2D>().unwrap().fill;
    let css = if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        let alpha = (f64::from(a) * 1000. / 255.).round() / 1000.;
        format!("rgba({r}, {g}, {b}, {alpha})")
    };
    Ok(JsString::from(css).into())
}
fn set_fill(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    let css = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
    if let Ok(color) = color::parse_color(css.trim()) {
        let color = color.to_alpha_color::<color::Srgb>().to_rgba8();
        obj.downcast_mut::<Context2D>().unwrap().fill = [color.r, color.g, color.b, color.a];
    }
    Ok(JsValue::undefined())
}
fn paint_rect(
    obj: &JsObject,
    args: &[JsValue],
    clear: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    use image::{Pixel, Rgba};
    let mut values = [0.; 4];
    for (i, v) in values.iter_mut().enumerate() {
        *v = required(args, i)?.to_number(cx)?;
    }
    let [x, y, w, h] = values;
    if !values.iter().all(|v| v.is_finite()) || w == 0. || h == 0. {
        return Ok(JsValue::undefined());
    }
    let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
    let (width, height) = dimensions(&canvas, cx)?;
    let mut state = obj.downcast_mut::<Context2D>().unwrap();
    let color = Rgba(state.fill);
    let dest = state
        .pixels
        .get_or_insert_with(|| RgbaImage::new(width, height));
    for row in y.min(y + h).floor() as u32..(y.max(y + h).ceil() as u32).min(height) {
        for col in x.min(x + w).floor() as u32..(x.max(x + w).ceil() as u32).min(width) {
            let p = dest.get_pixel_mut(col, row);
            if clear {
                *p = Rgba([0; 4]);
            } else {
                p.blend(&color);
            }
        }
    }
    state.dirty = true;
    Ok(JsValue::undefined())
}
fn receiver(this: &JsValue) -> JsResult<JsObject> {
    this.as_object()
        .filter(|o| o.is::<Context2D>())
        .ok_or_else(|| invalid("Expected CanvasRenderingContext2D"))
}
fn rect(args: &[JsValue], cx: &mut Context) -> JsResult<Rect> {
    let mut coords = [0; 4];
    for (i, value) in coords.iter_mut().enumerate() {
        let n = required(args, i)?.to_number(cx)?.trunc();
        if !(i32::MIN as f64..=i32::MAX as f64).contains(&n) {
            return Err(invalid("Invalid coordinate"));
        }
        *value = n as i32;
    }
    Ok(Rect::normalize(coords))
}
fn invoke(name: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    if matches!(name, "fillRect" | "clearRect") {
        return paint_rect(&obj, args, name == "clearRect", cx);
    }
    if name == "createImageData" {
        let (width, height) = if args.len() == 1 {
            let source = args[0]
                .as_object()
                .ok_or_else(|| invalid("Expected ImageData"))?;
            let image = source
                .downcast_ref::<ImageData>()
                .ok_or_else(|| invalid("Expected ImageData"))?;
            (image.width, image.height)
        } else {
            let size = |v: &JsValue, cx: &mut Context| -> JsResult<u32> {
                let n = v.to_number(cx)?.trunc();
                if !(i32::MIN as f64..=i32::MAX as f64).contains(&n) {
                    return Err(invalid("Invalid size"));
                }
                Ok((n as i32).unsigned_abs())
            };
            (size(required(args, 0)?, cx)?, size(required(args, 1)?, cx)?)
        };
        let settings = args.get_or_undefined(2).clone();
        let value = ImageData::data_constructor(
            &JsValue::undefined(),
            &[width.into(), height.into(), settings],
            cx,
        )?;
        return Ok(ImageData::from_data(value, cx)?.into());
    }
    if name == "getImageData" {
        let area = rect(args, cx)?;
        if area.w == 0 || area.h == 0 {
            return Err(event::exception("IndexSizeError", cx)?);
        }
        let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
        let source = snapshot(&canvas, cx)?;
        let Some(region) = area.crop(&source) else {
            return Err(JsNativeError::range()
                .with_message("ImageData exceeds the image budget")
                .into());
        };
        return Ok(ImageData::rgba(region, cx)?.into());
    }
    let source = required(args, 0)?
        .as_object()
        .ok_or_else(|| invalid("Expected pixel source"))?;
    let x = required(args, 1)?.to_i32(cx)?;
    let y = required(args, 2)?.to_i32(cx)?;
    let dirty = if name == "putImageData" && args.len() > 3 {
        Some(rect(&args[3..], cx)?)
    } else {
        None
    };
    let image = if name == "putImageData" {
        let data = source
            .downcast_ref::<ImageData>()
            .ok_or_else(|| invalid("Expected ImageData"))?;
        std::rc::Rc::new(data.pixels(cx)?)
    } else {
        if !source.is::<bitmap::Bitmap>() && !is_canvas(&source) {
            return Err(invalid("Expected CanvasImageSource"));
        }
        if args.len() != 3 {
            return Err(event::exception("NotSupportedError", cx)?);
        }
        bitmap::snapshot(&source, cx)?
    };
    let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
    let (w, h) = dimensions(&canvas, cx)?;
    let mut state = obj.downcast_mut::<Context2D>().unwrap();
    state.dirty = true;
    let dest = state.pixels.get_or_insert_with(|| RgbaImage::new(w, h));
    if let Some(d) = dirty {
        let x0 = d.x.max(0) as u32;
        let y0 = d.y.max(0) as u32;
        let x1 = d.x.saturating_add_unsigned(d.w).max(0) as u32;
        let y1 = d.y.saturating_add_unsigned(d.h).max(0) as u32;
        let dw = x1.min(image.width()).saturating_sub(x0);
        let dh = y1.min(image.height()).saturating_sub(y0);
        if dw > 0 && dh > 0 {
            let crop = imageops::crop_imm(&*image, x0, y0, dw, dh);
            imageops::replace(
                dest,
                &*crop,
                i64::from(x) + i64::from(x0),
                i64::from(y) + i64::from(y0),
            );
        }
    } else if name == "putImageData" {
        imageops::replace(dest, &*image, i64::from(x), i64::from(y));
    } else {
        imageops::overlay(dest, &*image, i64::from(x), i64::from(y));
    }
    Ok(JsValue::undefined())
}
impl Class for Context2D {
    const NAME: &'static str = "CanvasRenderingContext2D";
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
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(|this, _, _| {
                Ok(receiver(this)?
                    .downcast_ref::<Self>()
                    .unwrap()
                    .canvas
                    .clone()
                    .into())
            }),
        )
        .build();
        class.accessor(js_string!("canvas"), Some(getter), None, ACCESS);
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(fill_style),
        )
        .build();
        let setter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_fn_ptr(set_fill),
        )
        .length(1)
        .build();
        class.accessor(js_string!("fillStyle"), Some(getter), Some(setter), ACCESS);
        for (key, len) in [
            ("fillRect", 4),
            ("clearRect", 4),
            ("createImageData", 1),
            ("getImageData", 4),
            ("putImageData", 3),
            ("drawImage", 3),
        ] {
            class.method(
                JsString::from(key),
                len,
                NativeFunction::from_copy_closure(move |t, a, c| invoke(key, t, a, c)),
            );
        }
        Ok(())
    }
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<Context2D>()
}
