// Blink Canvas2DRecorderContext::drawImage, AdjustRectForCanvas and
// ClipRectsToImageRect. See upstream/NOTICES. Clip in f32 before rasterizing.
use super::paint::{Area, Paint};
use image::{Rgba, RgbaImage};

fn length(n: f32) -> f32 {
    if n > 8.0 * f32::EPSILON { n } else { 0. }
}

fn normalize([mut x, mut y, w, h]: [f64; 4]) -> [f32; 4] {
    if w < 0. {
        x -= w.abs();
    }
    if h < 0. {
        y -= h.abs();
    }
    let clamp = |v: f64| v.clamp(f32::MIN as f64, f32::MAX as f64) as f32;
    [
        clamp(x),
        clamp(y),
        length(clamp(w.abs())),
        length(clamp(h.abs())),
    ]
}

fn clip(size: (u32, u32), source: [f64; 4], dest: [f64; 4]) -> Option<([f32; 4], [f32; 4])> {
    let src = normalize(source);
    let dst = normalize(dest);
    let [x, y, w, h] = src;
    let [dx, dy, dw, dh] = dst;
    if w == 0. || h == 0. || dw == 0. || dh == 0. {
        return None;
    }
    let (width, height) = (size.0 as f32, size.1 as f32);
    if x >= 0. && y >= 0. && x + w <= width && y + h <= height {
        return Some((src, dst));
    }
    let (sx, sy) = (length(dw / w), length(dh / h));
    let (tx, ty) = (dx - x * sx, dy - y * sy);
    let (left, top) = (x.max(0.), y.max(0.));
    let w = length((x + w).min(width) - left);
    let h = length((y + h).min(height) - top);
    let target = [
        left * sx + tx,
        top * sy + ty,
        length(w * sx),
        length(h * sy),
    ];
    (w > 0. && h > 0. && target[2] > 0. && target[3] > 0. && target.iter().all(|n| n.is_finite()))
        .then_some(([left, top, w, h], target))
}

// Interpolate premultiplied components to avoid color from transparent pixels.
// Clamp to the image edges. Never allocate an intermediate scaled surface.
fn sample(image: &RgbaImage, x: f64, y: f64, smooth: bool) -> Rgba<u8> {
    let xmax = image.width() - 1;
    let ymax = image.height() - 1;
    if !smooth {
        return *image.get_pixel((x as u32).min(xmax), (y as u32).min(ymax));
    }
    let x = (x - 0.5).clamp(0., f64::from(xmax));
    let y = (y - 0.5).clamp(0., f64::from(ymax));
    interpolate(x, y, |i, j| {
        *image.get_pixel((i as u32).min(xmax), (j as u32).min(ymax))
    })
}

// Image draws clamp the four taps. Patterns wrap or discard each tap
// separately so filtering is continuous even across a tile boundary.
pub(super) fn interpolate(x: f64, y: f64, pixel_at: impl Fn(f64, f64) -> Rgba<u8>) -> Rgba<u8> {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    if fx == 0. && fy == 0. {
        return pixel_at(ix, iy);
    }
    let mut rgb = [0.; 3];
    let mut a = 0.;
    for (j, wy) in [(iy, 1. - fy), (iy + 1., fy)] {
        for (i, wx) in [(ix, 1. - fx), (ix + 1., fx)] {
            let pixel = pixel_at(i, j);
            let weight = wx * wy * f64::from(pixel[3]);
            a += weight;
            for k in 0..3 {
                rgb[k] += weight * f64::from(pixel[k]);
            }
        }
    }
    if a < 0.5 {
        return Rgba([0; 4]);
    }
    let [r, g, b] = rgb.map(|c| (c / a).round() as u8);
    Rgba([r, g, b, a.round() as u8])
}

pub(super) fn draw(paint: Paint, dest: &mut RgbaImage, image: &RgbaImage, coords: &[f64]) {
    let (w, h) = image.dimensions();
    let whole = [0., 0., f64::from(w), f64::from(h)];
    let (source, destination) = match *coords {
        [x, y] => (whole, [x, y, whole[2], whole[3]]),
        [x, y, dw, dh] => (whole, [x, y, dw, dh]),
        [sx, sy, sw, sh, x, y, dw, dh] => ([sx, sy, sw, sh], [x, y, dw, dh]),
        _ => unreachable!(),
    };
    let Some((src, dst)) = clip((w, h), source, destination) else {
        return;
    };
    let [sx, sy, sw, sh] = src.map(f64::from);
    let [dx, dy, dw, dh] = dst.map(f64::from);
    paint.render(dest, Area::new(dx, dy, dw, dh), |x, y| {
        Some(sample(
            image,
            sx + (x - dx) * sw / dw,
            sy + (y - dy) * sh / dh,
            paint.smooth,
        ))
    });
}

#[test]
#[ignore = "requires upstream/compare-draw.sh"]
fn blink_clip() {
    use std::io::Read;
    let mut vectors = std::io::BufReader::new(
        std::fs::File::open(std::env::var("BLINK_DRAW_VECTORS").unwrap()).unwrap(),
    );
    let mut bytes = [0; 18 * 4];
    for i in 0..100000 {
        vectors.read_exact(&mut bytes).unwrap();
        let f: [f32; 18] = std::array::from_fn(|j| {
            f32::from_ne_bytes(bytes[4 * j..4 * j + 4].try_into().unwrap())
        });
        let src = std::array::from_fn(|j| f64::from(f[2 + j]));
        let dst = std::array::from_fn(|j| f64::from(f[6 + j]));
        let result = clip((f[0] as u32, f[1] as u32), src, dst).unwrap_or_default();
        assert_eq!(result.0, f[10..14], "source {i}: {f:?}");
        assert_eq!(result.1, f[14..], "destination {i}: {f:?}");
    }
    assert_eq!(vectors.read(&mut bytes).unwrap(), 0);
    println!("Blink matched 100000 drawImage rectangle pairs");
}
