// HTMLCanvasElement::{toDataURL,toBlob}, OffscreenCanvas::convertToBlob,
// ImageEncoderUtils and ImageEncoder::ComputeJpegQuality. See upstream/NOTICES.
use super::*;
use base64::prelude::{BASE64_STANDARD, Engine as _};
use boa_engine::object::builtins::JsPromise;
use image::{
    ExtendedColorType, ImageEncoder,
    codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
};

#[derive(Clone, Copy)]
enum Format {
    Png,
    Jpeg(u8),
    Webp,
}

fn jpeg_quality(q: f64) -> u8 {
    if (0.0..=1.).contains(&q) {
        (q * 100. + 0.5) as u8
    } else {
        92
    }
}
impl Format {
    fn new(mime: &str, quality: f64) -> Self {
        if mime.eq_ignore_ascii_case("image/jpeg") {
            Self::Jpeg(jpeg_quality(quality))
        } else if mime.eq_ignore_ascii_case("image/webp") {
            Self::Webp
        } else {
            Self::Png
        }
    }
    fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg(_) => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
    fn encode(self, pixels: &RgbaImage) -> Option<Vec<u8>> {
        let (w, h) = pixels.dimensions();
        let mut out = Vec::new();
        match self {
            Self::Png => {
                PngEncoder::new(&mut out).write_image(pixels, w, h, ExtendedColorType::Rgba8)
            }
            // The current Rust WebP encoder supports lossless output only.
            Self::Webp => WebPEncoder::new_lossless(&mut out).write_image(
                pixels,
                w,
                h,
                ExtendedColorType::Rgba8,
            ),
            Self::Jpeg(q) => {
                // Chromium's JPEG encoder composites transparent pixels on black.
                let mut rgb = Vec::with_capacity(pixels.len() / 4 * 3);
                for p in pixels.pixels() {
                    for c in &p.0[..3] {
                        rgb.push(((u16::from(*c) * u16::from(p[3]) + 127) / 255) as u8);
                    }
                }
                JpegEncoder::new_with_quality(&mut out, q).write_image(
                    &rgb,
                    w,
                    h,
                    ExtendedColorType::Rgb8,
                )
            }
        }
        .ok()?;
        Some(out)
    }
    fn blob(self, pixels: &RgbaImage, cx: &mut Context) -> JsResult<JsValue> {
        match self.encode(pixels) {
            Some(bytes) => crate::blob::from_bytes(bytes, self.mime(), cx),
            None => Ok(JsValue::null()),
        }
    }
}
pub(in crate::events::dom) fn html(
    o: &JsObject,
    args: &[JsValue],
    as_blob: bool,
    cx: &mut Context,
) -> JsResult<JsValue> {
    if !is_canvas(o) {
        return Err(invalid("Expected HTMLCanvasElement"));
    }
    let callback = if as_blob {
        Some(
            required(args, 0)?
                .as_callable()
                .ok_or_else(|| invalid("Expected a Blob callback"))?,
        )
    } else {
        None
    };
    let index = usize::from(as_blob);
    let mime = args.get_or_undefined(index);
    let mime = if mime.is_undefined() {
        String::new()
    } else {
        mime.to_string(cx)?.to_std_string_lossy()
    };
    // HTML quality has IDL type any. Only numbers participate in encoding.
    let format = Format::new(
        &mime,
        args.get_or_undefined(index + 1)
            .as_number()
            .unwrap_or(f64::NAN),
    );
    let pixels = if pixels::fits(dimension(o, "width"), dimension(o, "height")) {
        Some(snapshot(o, cx)?)
    } else {
        None
    };
    if let Some(cb) = callback {
        crate::timers::queue_task(cx, move |cx| {
            let blob = match &pixels {
                Some(image) => format.blob(image, cx)?,
                None => JsValue::null(),
            };
            cb.call(&JsValue::undefined(), &[blob], cx)?;
            Ok(JsValue::undefined())
        });
        return Ok(JsValue::undefined());
    }
    let Some(bytes) = pixels.as_ref().and_then(|img| format.encode(img)) else {
        return Ok(js_string!("data:,").into());
    };
    Ok(JsString::from(format!(
        "data:{};base64,{}",
        format.mime(),
        BASE64_STANDARD.encode(bytes)
    ))
    .into())
}

pub(super) fn convert(o: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsPromise> {
    let options = args.get_or_undefined(0);
    let mut format = Format::Png;
    if !options.is_null_or_undefined() {
        let dict = options
            .as_object()
            .ok_or_else(|| invalid("Expected ImageEncodeOptions"))?;
        let q = dict.get(js_string!("quality"), cx)?;
        let quality = if q.is_undefined() {
            1.
        } else {
            q.to_number(cx)?
        };
        let mime = dict.get(js_string!("type"), cx)?;
        if !mime.is_undefined() {
            format = Format::new(&mime.to_string(cx)?.to_std_string_lossy(), quality);
        }
    }
    offscreen::attached(o, cx)?;
    if !pixels::fits(dimension(o, "width"), dimension(o, "height")) {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    if context_object(o).is_none() {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    let img = snapshot(o, cx)?;
    let (promise, settle) = JsPromise::new_pending(cx);
    crate::timers::queue_task(cx, move |cx| {
        let blob = format.blob(&img, cx)?;
        if blob.is_null() {
            let err = event::exception("EncodingError", cx)?.into_opaque(cx)?;
            settle.reject.call(&JsValue::undefined(), &[err], cx)?;
        } else {
            settle.resolve.call(&JsValue::undefined(), &[blob], cx)?;
        }
        Ok(JsValue::undefined())
    });
    Ok(promise)
}

#[test]
#[ignore = "requires upstream/compare-encode.sh"]
fn blink_encode() {
    use std::io::{BufRead, BufReader};
    let file = std::fs::File::open(std::env::var("BLINK_ENCODE_VECTORS").unwrap()).unwrap();
    let mut n = 0;
    for row in BufReader::new(file).lines() {
        let row = row.unwrap();
        let mut fields = row.split_ascii_whitespace();
        let mime = fields.next().unwrap();
        let q = f64::from_bits(fields.next().unwrap().parse().unwrap());
        assert_eq!(Format::new(mime, q).mime(), fields.next().unwrap());
        assert_eq!(
            jpeg_quality(q),
            fields.next().unwrap().parse::<u8>().unwrap()
        );
        n += 1;
    }
    assert_eq!(n, 100000);
    println!("Blink matched {n} canvas encoding MIME and JPEG quality decisions");
}
