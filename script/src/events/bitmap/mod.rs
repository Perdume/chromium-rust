// Rust bindings for Blink ImageBitmapFactories and ImageBitmap.
// See upstream/NOTICES. Only the first decoded frame is used.
mod data;
pub(super) mod pixels;

use super::*;
use boa_engine::{JsSymbol, object::builtins::JsPromise};
pub(super) use data::ImageData;
use image::{RgbaImage, imageops::FilterType};
use pixels::{Options, Rect};
use std::rc::Rc;

const GLOBAL: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);

fn properties<T: Class>(
    class: &mut ClassBuilder<'_>,
    keys: &[&'static str],
    read: fn(&T, &str) -> JsValue,
) {
    class.property(
        JsSymbol::to_string_tag(),
        JsString::from(T::NAME),
        Attribute::CONFIGURABLE,
    );
    for &key in keys {
        let getter = FunctionObjectBuilder::new(
            class.context().realm(),
            NativeFunction::from_copy_closure(move |this, _, _| {
                let obj = this
                    .as_object()
                    .ok_or_else(|| invalid("Invalid receiver"))?;
                let native = obj
                    .downcast_ref::<T>()
                    .ok_or_else(|| invalid("Invalid receiver"))?;
                Ok(read(&native, key))
            }),
        )
        .build();
        class.accessor(JsString::from(key), Some(getter), None, ACCESS);
    }
}

fn dictionary(v: &JsValue) -> JsResult<Option<JsObject>> {
    if v.is_null_or_undefined() {
        return Ok(None);
    }
    v.as_object()
        .map(Some)
        .ok_or_else(|| invalid("Expected dictionary"))
}

fn member(dict: &Option<JsObject>, key: &str, cx: &mut Context) -> JsResult<JsValue> {
    match dict {
        None => Ok(JsValue::undefined()),
        Some(o) => o.get(JsString::from(key), cx),
    }
}
fn choice(
    dict: &Option<JsObject>,
    key: &str,
    allowed: &[&str],
    cx: &mut Context,
) -> JsResult<String> {
    let value = member(dict, key, cx)?;
    if value.is_undefined() {
        return Ok(allowed[0].into());
    }
    let value = value.to_string(cx)?.to_std_string_lossy();
    if !allowed.contains(&value.as_str()) {
        return Err(invalid("Invalid image option"));
    }
    Ok(value)
}
fn size(dict: &Option<JsObject>, key: &str, cx: &mut Context) -> JsResult<Option<u32>> {
    let value = member(dict, key, cx)?;
    if value.is_undefined() {
        return Ok(None);
    }
    let number = value.to_number(cx)?.trunc();
    if !(0.0..=f64::from(u32::MAX)).contains(&number) {
        return Err(invalid("Image size must fit an unsigned long"));
    }
    Ok(Some(number as u32))
}

impl Options {
    fn parse(args: &[JsValue], cx: &mut Context) -> JsResult<Self> {
        let crop = match args.len() {
            1 | 2 => None,
            3 | 4 => return Err(invalid("Incomplete crop rectangle")),
            _ => Some(Rect::normalize([
                args[1].to_i32(cx)?,
                args[2].to_i32(cx)?,
                args[3].to_i32(cx)?,
                args[4].to_i32(cx)?,
            ])),
        };
        let dict = dictionary(args.get_or_undefined(if crop.is_some() { 5 } else { 1 }))?;
        // Web IDL converts dictionary members in lexical order.
        choice(&dict, "colorSpaceConversion", &["default", "none"], cx)?;
        let orientation = choice(
            &dict,
            "imageOrientation",
            &["from-image", "none", "flipY"],
            cx,
        )?;
        let premultiply = choice(
            &dict,
            "premultiplyAlpha",
            &["default", "premultiply", "none"],
            cx,
        )? != "none";
        let height = size(&dict, "resizeHeight", cx)?;
        let filter = match choice(
            &dict,
            "resizeQuality",
            &["low", "pixelated", "medium", "high"],
            cx,
        )?
        .as_str()
        {
            "pixelated" => FilterType::Nearest,
            "medium" => FilterType::CatmullRom,
            "high" => FilterType::Lanczos3,
            _ => FilterType::Triangle,
        };
        let width = size(&dict, "resizeWidth", cx)?;
        if let Some(rect) = crop
            && (rect.w == 0 || rect.h == 0)
        {
            return Err(JsNativeError::range()
                .with_message(if rect.w == 0 {
                    "The crop rect width is 0."
                } else {
                    "The crop rect height is 0."
                })
                .into());
        }
        if width == Some(0) || height == Some(0) {
            return Err(event::exception("InvalidStateError", cx)?);
        }
        Ok(Self {
            crop,
            width,
            height,
            filter,
            flip: orientation == "flipY",
            orient: orientation != "none",
            premultiply,
        })
    }
}

#[derive(Trace, Finalize, JsData)]
pub(super) struct Bitmap(#[unsafe_ignore_trace] pub Option<Rc<RgbaImage>>);

impl Class for Bitmap {
    const NAME: &'static str = "ImageBitmap";
    const ATTRIBUTES: Attribute = GLOBAL;
    const LENGTH: usize = 0;
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        properties::<Self>(class, &["width", "height"], |b, key| {
            b.0.as_ref()
                .map_or(0, |p| {
                    if key == "width" {
                        p.width()
                    } else {
                        p.height()
                    }
                })
                .into()
        });
        class.method(
            js_string!("close"),
            0,
            NativeFunction::from_copy_closure(|this, _, _| {
                let obj = this
                    .as_object()
                    .ok_or_else(|| invalid("Expected ImageBitmap"))?;
                obj.downcast_mut::<Self>()
                    .ok_or_else(|| invalid("Expected ImageBitmap"))?
                    .0 = None;
                Ok(JsValue::undefined())
            }),
        );
        Ok(())
    }
}

pub(super) fn clone_object(obj: &JsObject, cx: &mut Context) -> JsResult<Option<JsObject>> {
    if let Some(source) = obj.downcast_ref::<Bitmap>() {
        let Some(image) = source.0.clone() else {
            return Err(event::exception("DataCloneError", cx)?);
        };
        return Bitmap::from_data(Bitmap(Some(image)), cx).map(Some);
    }
    if let Some(source) = obj.downcast_ref::<ImageData>() {
        return source.duplicate(cx).map(Some);
    }
    Ok(None)
}

pub(super) fn snapshot(source: &JsObject, cx: &mut Context) -> JsResult<Rc<RgbaImage>> {
    if let Some(b) = source.downcast_ref::<Bitmap>() {
        if let Some(pixels) = &b.0 {
            return Ok(pixels.clone());
        }
        return Err(event::exception("InvalidStateError", cx)?);
    }
    if let Some(data) = source.downcast_ref::<ImageData>() {
        return data.pixels(cx).map(Rc::new);
    }
    if dom::pictures::is_image(source) {
        return dom::pictures::snapshot(source, cx);
    }
    dom::canvas::snapshot(source, cx).map(Rc::new)
}

fn prepare(args: &[JsValue], cx: &mut Context) -> JsResult<JsPromise> {
    let source = required(args, 0)?
        .as_object()
        .ok_or_else(|| invalid("Expected ImageBitmapSource"))?;
    let blob = crate::blob::data(&source);
    if blob.is_none()
        && !source.is::<Bitmap>()
        && !source.is::<ImageData>()
        && !dom::pictures::is_image(&source)
        && !dom::canvas::is_canvas(&source)
        && !dom::canvas::offscreen::is_offscreen(&source)
    {
        return Err(invalid("Expected ImageBitmapSource"));
    }
    let options = Options::parse(args, cx)?;
    // Snapshot mutable input after argument conversion. Blob bytes are
    // already immutable and decoding is deferred until a separate task.
    let pixels = if blob.is_some() {
        None
    } else {
        Some(snapshot(&source, cx)?)
    };
    let (promise, settle) = JsPromise::new_pending(cx);
    crate::timers::queue_task(cx, move |cx| {
        let image = match &blob {
            Some(input) => pixels::decode(input.bytes(), options.orient).map(Rc::new),
            None => pixels.clone(),
        };
        if let Some(output) = image.as_ref().and_then(|i| options.transform(i)) {
            let result = Bitmap::from_data(Bitmap(Some(Rc::new(output))), cx)?;
            settle
                .resolve
                .call(&JsValue::undefined(), &[result.into()], cx)?;
        } else {
            let message = if image.is_none() {
                "The source image could not be decoded."
            } else {
                "The ImageBitmap could not be allocated."
            };
            let error =
                exception::with_message("InvalidStateError", Some(message), cx)?.into_opaque(cx)?;
            settle.reject.call(&JsValue::undefined(), &[error], cx)?;
        }
        Ok(JsValue::undefined())
    });
    Ok(promise)
}
pub(super) fn install(cx: &mut Context) -> JsResult<()> {
    cx.register_global_class::<ImageData>()?;
    cx.register_global_class::<Bitmap>()?;
    cx.register_global_builtin_callable(
        js_string!("createImageBitmap"),
        1,
        NativeFunction::from_copy_closure(|_, args, cx| {
            Ok(match prepare(args, cx) {
                Ok(p) => p,
                Err(error) => JsPromise::reject(error, cx)?,
            }
            .into())
        }),
    )
}
