// Blink NormalizedCropRect and ParseDstSize. See upstream/NOTICES.
// The script process has a 512 MiB address space. Bound the decoder,
// source, crop, destination and intermediate resize surfaces separately.
use image::{
    DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage,
    imageops::{self, FilterType},
};
use std::io::Cursor;

pub(in crate::events) const MAX_BYTES: usize = 16 * 1024 * 1024;
pub(in crate::events) fn fits(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && w <= 8192 && h <= 8192 && w as usize * h as usize <= MAX_BYTES / 4
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::events) struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}
impl Rect {
    pub fn normalize([x, y, w, h]: [i32; 4]) -> Self {
        Self {
            x: x.saturating_add(w.min(0)),
            y: y.saturating_add(h.min(0)),
            w: w.saturating_abs() as u32,
            h: h.saturating_abs() as u32,
        }
    }
    pub fn full(source: &RgbaImage) -> Self {
        Self {
            x: 0,
            y: 0,
            w: source.width(),
            h: source.height(),
        }
    }
    pub fn size(self, width: Option<u32>, height: Option<u32>) -> (u32, u32) {
        match (width, height) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => (w, (w as f32 / self.w as f32 * self.h as f32).ceil() as u32),
            (None, Some(h)) => ((h as f32 / self.h as f32 * self.w as f32).ceil() as u32, h),
            (None, None) => (self.w, self.h),
        }
    }
    pub fn crop(self, source: &RgbaImage) -> Option<RgbaImage> {
        if !fits(self.w, self.h) {
            return None;
        }
        let mut region = RgbaImage::new(self.w, self.h);
        imageops::replace(&mut region, source, -i64::from(self.x), -i64::from(self.y));
        Some(region)
    }
}

pub(in crate::events) fn decode(bytes: &[u8], orient: bool) -> Option<RgbaImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some((MAX_BYTES * 2) as u64);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if !fits(w, h) || decoder.total_bytes() > (MAX_BYTES * 2) as u64 {
        return None;
    }
    let orientation = orient.then(|| decoder.orientation().ok()).flatten();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    Some(image.into_rgba8())
}

pub(in crate::events) struct Options {
    pub crop: Option<Rect>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub filter: FilterType,
    pub flip: bool,
    pub orient: bool,
    pub premultiply: bool,
}
impl Options {
    pub fn transform(&self, source: &RgbaImage) -> Option<RgbaImage> {
        let rect = self.crop.unwrap_or_else(|| Rect::full(source));
        let (w, h) = rect.size(self.width, self.height);
        if !fits(w, h) || !fits(rect.w, h) {
            return None;
        }
        let mut out = rect.crop(source)?;
        if self.flip {
            imageops::flip_vertical_in_place(&mut out);
        }
        // Keep a straight RGBA8 backing store for canvas reads. Filter
        // premultiplied components so transparent colors do not bleed.
        if self.premultiply {
            for p in out.pixels_mut() {
                let a = u16::from(p[3]);
                for c in &mut p.0[..3] {
                    *c = ((u16::from(*c) * a + 127) / 255) as u8;
                }
            }
        }
        if (w, h) != out.dimensions() {
            out = imageops::resize(&out, w, h, self.filter);
        }
        if self.premultiply {
            for p in out.pixels_mut() {
                let a = u16::from(p[3]);
                for c in &mut p.0[..3] {
                    *c = (u16::from(*c) * 255 + a / 2)
                        .checked_div(a)
                        .unwrap_or(0)
                        .min(255) as u8;
                }
            }
        }
        Some(out)
    }
}

#[test]
#[ignore = "requires upstream/compare-bitmap.sh"]
fn blink_crop_resize() {
    let path = std::env::var("BLINK_BITMAP_VECTORS").unwrap();
    let vectors = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in vectors.lines() {
        let v: Vec<i32> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let area = Rect::normalize([v[0], v[1], v[2], v[3]]);
        assert_eq!(
            [area.x, area.y, area.w as i32, area.h as i32],
            v[6..10],
            "{line}"
        );
        let optional = |n: i32| (n != 0).then_some(n as u32);
        assert_eq!(
            area.size(optional(v[4]), optional(v[5])),
            (v[10] as u32, v[11] as u32),
            "{line}"
        );
        count += 1;
    }
    assert_eq!(count, 100000);
    println!("Blink matched {count} bitmap crop and resize decisions");
}

#[test]
fn decode_sniffs_bytes_and_rejects_truncation() {
    use image::{ImageFormat, Rgb, RgbImage};
    let original = RgbImage::from_pixel(7, 4, Rgb([24, 143, 192]));
    for format in [
        ImageFormat::Png,
        ImageFormat::Gif,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Bmp,
    ] {
        let mut bytes = Cursor::new(Vec::new());
        original.write_to(&mut bytes, format).unwrap();
        let raw = bytes.into_inner();
        let decoded = decode(&raw, true).unwrap();
        assert_eq!(decoded.dimensions(), (7, 4));
        let first = decoded.get_pixel(0, 0);
        for (v, expected) in first.0.into_iter().zip([24, 143, 192, 255]) {
            assert!(v.abs_diff(expected) <= 3, "{format:?} {first:?}");
        }
        assert!(decode(&raw[..12], true).is_none());
    }
    assert!(decode(b"", true).is_none());
}

#[test]
fn bounded_geometry() {
    assert!(!fits(8193, 1));
    assert!(!fits(8192, 8192));
    assert!(!fits(0, 1));
    assert!(fits(2048, 2048));
    let r = Rect::normalize([i32::MIN, i32::MAX, i32::MIN, -1]);
    assert_eq!(r.x, i32::MIN);
    assert_eq!(r.w, i32::MAX as u32);
    assert!(r.crop(&RgbaImage::new(1, 1)).is_none());
}
