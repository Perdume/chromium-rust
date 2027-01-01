// HTMLCanvasElement and the ImageData methods of BaseRenderingContext2D.
// See upstream/NOTICES. Surfaces are created lazily and reset on resize.
mod renderer;
use renderer::Renderer;
mod draw;
pub(super) mod encode;
mod gradient;
mod matrix;
pub(in crate::events) mod offscreen;
mod paint;
mod path;
mod pattern;
pub(super) mod text;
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
    paint: paint::Paint,
    saved: Vec<paint::Paint>,
    #[unsafe_ignore_trace]
    path: path::Path,
    dirty: bool,
}
pub(in crate::events) fn is_canvas(o: &JsObject) -> bool {
    o.downcast_ref::<Target>().is_some_and(|t| {
        t.dom
            .as_ref()
            .is_some_and(|n| n.kind == 1 && n.html() && n.name == "CANVAS")
    })
}
fn context_object(o: &JsObject) -> Option<JsObject> {
    let target = o.downcast_ref::<Target>().unwrap();
    if let Some(s) = &target.offscreen {
        s.context.clone()
    } else {
        target.dom.as_ref()?.canvas_context.clone()
    }
}
pub(super) fn dimension(o: &JsObject, key: &str) -> u32 {
    if let Some(t) = o.downcast_ref::<Target>()
        && let Some(s) = &t.offscreen
    {
        return if key == "width" { s.width } else { s.height };
    }
    attribute_size(o, key).unwrap_or(if key == "width" { 300 } else { 150 })
}
pub(super) fn attribute_size(o: &JsObject, key: &str) -> Option<u32> {
    attr(o, key).and_then(|s| {
        let s = s.to_std_string_lossy();
        let s = s.trim_start_matches([' ', '\t', '\n', '\r', '\u{c}']);
        let s = s.strip_prefix('+').unwrap_or(s);
        let len = s.bytes().take_while(u8::is_ascii_digit).count();
        s[..len].parse::<i32>().ok().map(|v| v as u32)
    })
}
pub(super) fn reset(o: &JsObject) {
    if let Some(context) = context_object(o) {
        let Some(mut state) = context.downcast_mut::<Context2D>() else {
            return;
        };
        state.pixels = None;
        state.paint = paint::Paint::new(state.paint.opaque);
        state.saved.clear();
        state.path = path::Path::default();
        state.dirty = true;
    }
}
pub(super) fn context(o: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let off = offscreen::is_offscreen(o);
    if !off && !is_canvas(o) {
        return Err(invalid("Expected HTMLCanvasElement"));
    }
    let id = required(args, 0)?.to_string(cx)?.to_std_string_lossy();
    if off
        && !matches!(
            id.as_str(),
            "2d" | "webgl" | "webgl2" | "bitmaprenderer" | "webgpu"
        )
    {
        return Err(invalid("Unknown OffscreenRenderingContextType"));
    }
    let alpha = match args.get_or_undefined(1) {
        v if v.is_null_or_undefined() => true,
        v => {
            let a = v
                .as_object()
                .ok_or_else(|| invalid("Expected context options"))?
                .get(js_string!("alpha"), cx)?;
            a.is_undefined() || a.to_boolean()
        }
    };
    if off {
        offscreen::attached(o, cx)?;
    } else if get(o, |n| n.placeholder) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    if !matches!(id.as_str(), "2d" | "bitmaprenderer") {
        return Ok(JsValue::null());
    }
    if let Some(context) = context_object(o) {
        return Ok(if context.is::<Renderer>() == (id == "bitmaprenderer") {
            context.into()
        } else {
            JsValue::null()
        });
    }
    let context = if id == "bitmaprenderer" {
        Renderer::create(o, alpha, cx)?
    } else {
        make_context(o, alpha, cx)?
    };
    if off {
        offscreen::write(o, |s| s.context = Some(context.clone()));
        offscreen::present(o, cx);
    } else {
        update(o, |n| n.canvas_context = Some(context.clone()));
    }
    Ok(context.into())
}
fn make_context(o: &JsObject, alpha: bool, cx: &mut Context) -> JsResult<JsObject> {
    let context = Context2D::from_data(
        Context2D {
            canvas: o.clone(),
            pixels: None,
            paint: paint::Paint::new(!alpha),
            saved: Vec::new(),
            path: path::Path::default(),
            dirty: !alpha,
        },
        cx,
    )?;
    if offscreen::is_offscreen(o) {
        let proto = cx
            .get_global_class::<OffscreenContext>()
            .unwrap()
            .prototype();
        context.set_prototype(Some(proto));
    }
    Ok(context)
}
fn dimensions(node: &JsObject, cx: &mut Context) -> JsResult<(u32, u32)> {
    let (w, h) = (dimension(node, "width"), dimension(node, "height"));
    if !pixels::fits(w, h) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    Ok((w, h))
}

pub(in crate::events) fn snapshot(node: &JsObject, cx: &mut Context) -> JsResult<RgbaImage> {
    if offscreen::is_offscreen(node) {
        offscreen::attached(node, cx)?;
    }
    let (w, h) = dimensions(node, cx)?;
    if let Some(obj) = context_object(node) {
        if let Some(renderer) = obj.downcast_ref::<Renderer>() {
            return Ok(renderer
                .pixels
                .as_deref()
                .cloned()
                .unwrap_or_else(|| RgbaImage::new(w, h)));
        }
        let state = obj.downcast_ref::<Context2D>().unwrap();
        return Ok(state
            .pixels
            .clone()
            .unwrap_or_else(|| state.paint.blank(w, h)));
    }
    Ok(RgbaImage::new(w, h))
}
// Send each changed backing store once. Do not expose it as a DOM attribute.
pub(super) fn frame(o: &JsObject, remaining: &mut usize) -> JsResult<Option<serde_json::Value>> {
    let Some(context) = context_object(o) else {
        return Ok(None);
    };
    if let Some(mut renderer) = context.downcast_mut::<Renderer>() {
        return renderer.frame(remaining);
    }
    let mut state = context.downcast_mut::<Context2D>().unwrap();
    if !state.dirty {
        return Ok(None);
    }
    if state.paint.opaque && state.pixels.is_none() {
        let (w, h) = (dimension(o, "width"), dimension(o, "height"));
        if pixels::fits(w, h) {
            state.pixels = Some(state.paint.blank(w, h));
        }
    }
    let frame = serialize_frame(state.pixels.as_ref(), remaining)?;
    state.dirty = false;
    Ok(Some(frame))
}
pub(super) fn serialize_frame(
    pixels: Option<&RgbaImage>,
    remaining: &mut usize,
) -> JsResult<serde_json::Value> {
    use base64::prelude::{BASE64_STANDARD, Engine as _};
    let frame = if let Some(image) = pixels {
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
    Ok(frame)
}

fn get_style(key: &str, this: &JsValue) -> JsResult<JsValue> {
    let p = receiver(this)?
        .downcast_ref::<Context2D>()
        .unwrap()
        .paint
        .clone();
    Ok(match key {
        "fillStyle" => p.fill.value(),
        "strokeStyle" => p.stroke.value(),
        "globalAlpha" => p.alpha.into(),
        "globalCompositeOperation" => JsString::from(p.mode).into(),
        "imageSmoothingEnabled" => p.smooth.into(),
        "lineWidth" => p.line_width.into(),
        "lineCap" => JsString::from(p.cap).into(),
        "lineJoin" => JsString::from(p.join).into(),
        "lineDashOffset" => p.dash_offset.into(),
        "miterLimit" => p.miter_limit.into(),
        _ => JsString::from(p.text.get(key).as_str()).into(),
    })
}
fn set_style(key: &str, this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = receiver(this)?;
    let v = required(args, 0)?;
    // Convert first: user-provided valueOf/toString can re-enter the canvas.
    match key {
        "lineCap" | "lineJoin" => {
            let value = v.to_string(cx)?.to_std_string_lossy();
            let mut st = obj.downcast_mut::<Context2D>().unwrap();
            if key == "lineCap" {
                if let Some(cap) = ["butt", "square", "round"]
                    .into_iter()
                    .find(|s| *s == value)
                {
                    st.paint.cap = cap;
                }
            } else if let Some(join) = ["miter", "bevel", "round"]
                .into_iter()
                .find(|s| *s == value)
            {
                st.paint.join = join;
            }
        }
        "lineDashOffset" | "miterLimit" => {
            let n = v.to_number(cx)?;
            let mut st = obj.downcast_mut::<Context2D>().unwrap();
            if n.is_finite() {
                if key == "lineDashOffset" {
                    st.paint.dash_offset = n;
                } else if n > 0. {
                    st.paint.miter_limit = n;
                }
            }
        }
        "lineWidth" | "globalAlpha" => {
            let n = v.to_number(cx)?;
            let mut state = obj.downcast_mut::<Context2D>().unwrap();
            if key == "lineWidth" {
                if n > 0. && n.is_finite() {
                    state.paint.line_width = n;
                }
            } else if (0.0..=1.).contains(&n) {
                state.paint.alpha = n;
            }
        }
        "imageSmoothingEnabled" => {
            obj.downcast_mut::<Context2D>().unwrap().paint.smooth = v.to_boolean()
        }
        "globalCompositeOperation" => {
            let s = v.to_string(cx)?.to_std_string_lossy();
            if let Some(mode) = paint::MODES.into_iter().find(|m| *m == s) {
                obj.downcast_mut::<Context2D>().unwrap().paint.mode = mode;
            }
        }
        "fillStyle" | "strokeStyle" => {
            if let Some(style) = gradient::Style::from_value(v, cx)? {
                let mut state = obj.downcast_mut::<Context2D>().unwrap();
                if key == "fillStyle" {
                    state.paint.fill = style;
                } else {
                    state.paint.stroke = style;
                }
            }
        }
        _ => {
            let value = v.to_string(cx)?.to_std_string_lossy();
            let mut state = obj.downcast_mut::<Context2D>().unwrap();
            let canvas = state.canvas.clone();
            state.paint.text.set(key, &value, &canvas);
        }
    }
    Ok(JsValue::undefined())
}

fn numbers<const N: usize>(args: &[JsValue], cx: &mut Context) -> JsResult<[f64; N]> {
    if args.len() < N {
        return Err(invalid("Not enough arguments"));
    }
    let mut values = [0.; N];
    for (value, arg) in values.iter_mut().zip(args) {
        *value = arg.to_number(cx)?;
    }
    Ok(values)
}
fn transform(name: &str, obj: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let matrix = match name {
        "translate" => {
            let [x, y] = numbers(args, cx)?;
            [1., 0., 0., 1., x, y]
        }
        "scale" => {
            let [x, y] = numbers(args, cx)?;
            [x, 0., 0., y, 0., 0.]
        }
        "rotate" => {
            let [angle] = numbers(args, cx)?;
            let (sin, cos) = angle.sin_cos();
            [cos, sin, -sin, cos, 0., 0.]
        }
        "resetTransform" => paint::IDENTITY,
        "setTransform" if args.len() <= 1 => matrix::dictionary(args.get_or_undefined(0), cx)?,
        _ => numbers(args, cx)?,
    };
    if matrix.iter().all(|n| n.is_finite()) {
        let mut state = obj.downcast_mut::<Context2D>().unwrap();
        if matches!(name, "resetTransform" | "setTransform") {
            state.paint.transform = matrix;
        } else {
            state
                .paint
                .concat(matrix.map(|n| n.clamp(f32::MIN as f64, f32::MAX as f64)));
        }
    }
    Ok(JsValue::undefined())
}
fn with_pixels(
    obj: &JsObject,
    cx: &mut Context,
    paint: impl FnOnce(paint::Paint, &mut RgbaImage),
) -> JsResult<JsValue> {
    let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
    let (width, height) = (dimension(&canvas, "width"), dimension(&canvas, "height"));
    if width == 0 || height == 0 {
        return Ok(JsValue::undefined());
    }
    if !pixels::fits(width, height) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    let mut state = obj.downcast_mut::<Context2D>().unwrap();
    let style = state.paint.clone();
    let dest = state
        .pixels
        .get_or_insert_with(|| style.blank(width, height));
    paint(style, dest);
    state.dirty = true;
    Ok(JsValue::undefined())
}
fn image_source(args: &[JsValue]) -> JsResult<JsObject> {
    required(args, 0)?
        .as_object()
        .filter(|o| {
            o.is::<bitmap::Bitmap>()
                || pictures::is_image(o)
                || is_canvas(o)
                || offscreen::is_offscreen(o)
        })
        .ok_or_else(|| invalid("Expected CanvasImageSource"))
}
fn draw_image(obj: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let source = image_source(args)?;
    let count = match args.len() {
        3 => 2,
        5 => 4,
        9.. => 8,
        _ => return Err(invalid("Expected 3, 5 or 9 drawImage arguments")),
    };
    let mut values = [0.; 8];
    let coords = &mut values[..count];
    for (v, arg) in coords.iter_mut().zip(&args[1..]) {
        *v = arg.to_number(cx)?;
    }
    // Snapshot after all conversions, before borrowing the target for self-draws.
    if pictures::is_image(&source) && pictures::unavailable(&source) {
        return Ok(JsValue::undefined());
    }
    let image = bitmap::snapshot(&source, cx)?;
    if !coords.iter().all(|n| n.is_finite()) {
        return Ok(JsValue::undefined());
    }
    with_pixels(obj, cx, |paint, dest| {
        draw::draw(paint, dest, &image, coords)
    })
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
    match name {
        "fillText" | "strokeText" | "measureText" => return text::invoke(name, &obj, args, cx),
        "reset" => {
            let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
            reset(&canvas);
            return Ok(JsValue::undefined());
        }
        "createPattern" => return pattern::create(args, cx),
        "getTransform" => {
            return matrix::value(obj.downcast_ref::<Context2D>().unwrap().paint.transform, cx);
        }
        "createLinearGradient" | "createRadialGradient" | "createConicGradient" => {
            return gradient::create(name, args, cx);
        }
        "getLineDash" | "setLineDash" | "stroke" | "strokeRect" | "isPointInPath"
        | "isPointInStroke" | "ellipse" | "arcTo" | "roundRect" | "quadraticCurveTo"
        | "bezierCurveTo" | "arc" | "beginPath" | "moveTo" | "lineTo" | "closePath" | "rect"
        | "fill" | "clip" => {
            return path::invoke(name, &obj, args, cx);
        }
        "save" | "restore" => {
            let mut state = obj.downcast_mut::<Context2D>().unwrap();
            if name == "save" {
                let p = state.paint.clone();
                state.saved.push(p);
            } else if let Some(p) = state.saved.pop() {
                state.paint = p;
            }
            return Ok(JsValue::undefined());
        }
        "rotate" | "scale" | "translate" | "transform" | "setTransform" | "resetTransform" => {
            return transform(name, &obj, args, cx);
        }
        "fillRect" | "clearRect" => {
            let values = numbers::<4>(args, cx)?;
            if !values.iter().all(|v| v.is_finite()) || values[2] == 0. || values[3] == 0. {
                return Ok(JsValue::undefined());
            }
            return with_pixels(&obj, cx, |p, dest| p.rectangle(dest, name, values));
        }
        "drawImage" => return draw_image(&obj, args, cx),
        _ => {}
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
    let dirty = if args.len() > 3 {
        Some(rect(&args[3..], cx)?)
    } else {
        None
    };
    let mut image = source
        .downcast_ref::<ImageData>()
        .ok_or_else(|| invalid("Expected ImageData"))?
        .pixels(cx)?;
    with_pixels(&obj, cx, |style, dest| {
        if style.opaque {
            for pixel in image.pixels_mut() {
                pixel[3] = 255;
            }
        }
        if let Some(d) = dirty {
            let x0 = d.x.max(0) as u32;
            let y0 = d.y.max(0) as u32;
            let x1 = d.x.saturating_add_unsigned(d.w).max(0) as u32;
            let y1 = d.y.saturating_add_unsigned(d.h).max(0) as u32;
            let dw = x1.min(image.width()).saturating_sub(x0);
            let dh = y1.min(image.height()).saturating_sub(y0);
            if dw > 0 && dh > 0 {
                let crop = imageops::crop_imm(&image, x0, y0, dw, dh);
                imageops::replace(
                    dest,
                    &*crop,
                    i64::from(x) + i64::from(x0),
                    i64::from(y) + i64::from(y0),
                );
            }
        } else {
            imageops::replace(dest, &image, i64::from(x), i64::from(y));
        }
    })
}
impl Class for Context2D {
    const NAME: &'static str = "CanvasRenderingContext2D";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        bind_context(class, Self::NAME)
    }
}
#[derive(JsData, Trace, Finalize)]
struct OffscreenContext;
impl Class for OffscreenContext {
    const NAME: &'static str = "OffscreenCanvasRenderingContext2D";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        bind_context(class, Self::NAME)
    }
}
fn bind_context(class: &mut ClassBuilder<'_>, name: &'static str) -> JsResult<()> {
    class.property(
        JsSymbol::to_string_tag(),
        JsString::from(name),
        Attribute::CONFIGURABLE,
    );
    let getter = FunctionObjectBuilder::new(
        class.context().realm(),
        NativeFunction::from_copy_closure(|this, _, _| {
            Ok(receiver(this)?
                .downcast_ref::<Context2D>()
                .unwrap()
                .canvas
                .clone()
                .into())
        }),
    )
    .build();
    class.accessor(js_string!("canvas"), Some(getter), None, ACCESS);
    for key in [
        "font",
        "textAlign",
        "textBaseline",
        "direction",
        "fontKerning",
        "letterSpacing",
        "wordSpacing",
        "fontVariantCaps",
        "fontStretch",
        "textRendering",
        "fillStyle",
        "strokeStyle",
        "lineWidth",
        "lineJoin",
        "lineCap",
        "miterLimit",
        "lineDashOffset",
        "globalAlpha",
        "globalCompositeOperation",
        "imageSmoothingEnabled",
    ] {
        let get = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, _| get_style(key, this)),
        )
        .build();
        let set = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(move |t, a, c| set_style(key, t, a, c)),
        )
        .length(1)
        .build();
        class.accessor(JsString::from(key), Some(get), Some(set), ACCESS);
    }
    for (key, len) in [
        ("fillText", 3),
        ("strokeText", 3),
        ("measureText", 1),
        ("reset", 0),
        ("createPattern", 2),
        ("getTransform", 0),
        ("stroke", 0),
        ("setLineDash", 1),
        ("getLineDash", 0),
        ("isPointInPath", 2),
        ("isPointInStroke", 2),
        ("ellipse", 7),
        ("arcTo", 5),
        ("roundRect", 4),
        ("quadraticCurveTo", 4),
        ("bezierCurveTo", 6),
        ("arc", 5),
        ("createLinearGradient", 4),
        ("createRadialGradient", 6),
        ("createConicGradient", 3),
        ("beginPath", 0),
        ("closePath", 0),
        ("moveTo", 2),
        ("lineTo", 2),
        ("rect", 4),
        ("fill", 0),
        ("clip", 0),
        ("save", 0),
        ("restore", 0),
        ("translate", 2),
        ("scale", 2),
        ("rotate", 1),
        ("transform", 6),
        ("setTransform", 0),
        ("resetTransform", 0),
        ("strokeRect", 4),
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
            NativeFunction::from_copy_closure(move |t, a, c| {
                let result = invoke(key, t, a, c)?;
                if matches!(
                    key,
                    "fillRect"
                        | "clearRect"
                        | "strokeRect"
                        | "putImageData"
                        | "drawImage"
                        | "fillText"
                        | "strokeText"
                        | "reset"
                        | "fill"
                        | "stroke"
                ) {
                    let canvas = receiver(t)?
                        .downcast_ref::<Context2D>()
                        .unwrap()
                        .canvas
                        .clone();
                    offscreen::present(&canvas, c);
                }
                Ok(result)
            }),
        );
    }
    Ok(())
}
pub(super) fn install(host: &JsObject, cx: &mut Context) -> JsResult<JsObject> {
    cx.register_global_class::<text::TextMetrics>()?;
    cx.register_global_class::<path::Path2D>()?;
    cx.register_global_class::<path::DomPoint>()?;
    cx.register_global_class::<pattern::Pattern>()?;
    cx.register_global_class::<matrix::Matrix>()?;
    cx.register_global_class::<gradient::Gradient>()?;
    cx.register_global_class::<Renderer>()?;
    cx.register_global_class::<Context2D>()?;
    cx.register_global_class::<OffscreenContext>()?;
    offscreen::install(host, cx)
}

#[test]
#[ignore = "requires upstream/compare-pattern.sh"]
fn pattern_vectors() {
    use std::io::Read;
    let data = std::fs::read(std::env::var("PATTERN_VECTORS").unwrap()).unwrap();
    let mut bytes = data.as_slice();
    fn read<const N: usize>(bytes: &mut &[u8]) -> [u8; N] {
        let mut result = [0; N];
        bytes.read_exact(&mut result).unwrap();
        result
    }
    for _ in 0..10 {
        let n = read::<1>(&mut bytes)[0] as usize;
        let name = std::str::from_utf8(&bytes[..n]).unwrap();
        bytes = &bytes[n..];
        let expected = read::<1>(&mut bytes)[0];
        let actual = pattern::repeat_mode(name).map_or(255, |[x, y]| u8::from(x) + 2 * u8::from(y));
        assert_eq!(actual, expected, "{name:?}");
    }
    for i in 0..100000 {
        let mask = u32::from_ne_bytes(read(&mut bytes));
        let fields = std::array::from_fn(|k| {
            let value = f64::from_ne_bytes(read(&mut bytes));
            (mask & (1 << k) != 0).then_some(value)
        });
        let ok = read::<1>(&mut bytes)[0] != 0;
        let expected: [f64; 6] = std::array::from_fn(|_| f64::from_ne_bytes(read(&mut bytes)));
        let result = matrix::fixup(fields);
        assert_eq!(result.is_some(), ok, "{i}: {fields:?}");
        if let Some(m) = result {
            for (a, b) in m.into_iter().zip(expected) {
                assert!(a == b || a.is_nan() && b.is_nan(), "{i}: {fields:?}");
            }
        }
        let [start, end, a, b] = std::array::from_fn(|_| f32::from_ne_bytes(read(&mut bytes)));
        assert_eq!(
            path::angles(start, end, i % 2 == 1),
            (a, b),
            "{i}: {start}, {end}"
        );
    }
    assert!(bytes.is_empty());
    println!(
        "Blink matched 10 repetition strings, 100000 DOMMatrix2DInit dictionaries and 100000 arc angle pairs"
    );
}
