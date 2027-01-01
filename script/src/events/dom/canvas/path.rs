// CanvasPath stores vertices in canvas coordinates when commands are issued.
// The current path is independent of the saved drawing state.
use super::*;

type Point = [f64; 2];
#[derive(Default)]
pub(super) struct Path {
    contours: Vec<Vec<Point>>,
}

impl Path {
    fn command(&mut self, name: &str, matrix: [f64; 6], [x, y, w, h]: [f64; 4]) {
        let [a, b, c, d, e, f] = matrix;
        let map = |x, y| [a * x + c * y + e, b * x + d * y + f];
        let point = map(x, y);
        match name {
            "beginPath" => self.contours.clear(),
            "moveTo" => self.contours.push(vec![point]),
            "lineTo" => {
                if let Some(points) = self.contours.last_mut() {
                    points.push(point);
                } else {
                    self.contours.push(vec![point]);
                }
            }
            "closePath" => {
                if let Some(points) = self.contours.last()
                    && points.len() > 1
                {
                    // The contour closes implicitly in mask(). A subsequent
                    // lineTo starts at the first vertex, even after a transform.
                    self.contours.push(vec![points[0]]);
                }
            }
            "rect" => {
                self.contours
                    .push(vec![point, map(x + w, y), map(x + w, y + h), map(x, y + h)]);
                self.contours.push(vec![point]);
            }
            _ => unreachable!(),
        }
    }

    // Allocate only the visible extent of a filled path. A persistent clip
    // instead uses canvas coordinates so nested masks intersect directly.
    fn bounds(&self, w: u32, h: u32) -> [usize; 4] {
        let mut left = w;
        let mut top = h;
        let mut right = 0;
        let mut bottom = 0;
        for &[x, y] in self.contours.iter().filter(|p| p.len() >= 3).flatten() {
            left = left.min(x.floor() as u32);
            top = top.min(y.floor() as u32);
            right = right.max(x.ceil() as u32);
            bottom = bottom.max(y.ceil() as u32);
        }
        [
            left,
            top,
            right.min(w).saturating_sub(left),
            bottom.min(h).saturating_sub(top),
        ]
        .map(|v| v as usize)
    }
    // Scan pixel centers with half-open vertical edges. Opposite edge
    // directions cancel for the nonzero rule, including shared vertices.
    fn mask(&self, [left, top, width, height]: [usize; 4], even_odd: bool) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let mut out = vec![0; width * height];
        let mut hits = Vec::new();
        for (j, row) in out.chunks_exact_mut(width).enumerate() {
            hits.clear();
            let y = (top + j) as f64 + 0.5;
            for points in self.contours.iter().filter(|p| p.len() >= 3) {
                let [mut x0, mut y0] = points[points.len() - 1];
                for &[x1, y1] in points {
                    if (y0 <= y) != (y1 <= y) {
                        let x = x0 + (y - y0) / (y1 - y0) * (x1 - x0);
                        let col = ((x - 0.5).ceil() as usize).saturating_sub(left).min(width);
                        hits.push((col, if y0 < y1 { 1i32 } else { -1 }));
                    }
                    [x0, y0] = [x1, y1];
                }
            }
            hits.sort_unstable();
            let (mut last, mut winding) = (0, 0);
            for &(col, delta) in &hits {
                let inside = if even_odd {
                    winding % 2 != 0
                } else {
                    winding != 0
                };
                if inside {
                    row[last..col].fill(1);
                }
                last = col;
                winding += delta;
            }
        }
        out
    }
}
pub(super) fn invoke(
    name: &str,
    obj: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    if name == "arc" {
        return arc(obj, args, cx);
    }
    if !matches!(name, "fill" | "clip") {
        let values = match name {
            "moveTo" | "lineTo" => {
                let [x, y] = numbers(args, cx)?;
                [x, y, 0., 0.]
            }
            "rect" => numbers(args, cx)?,
            _ => [0.; 4],
        };
        if values.iter().all(|v| v.is_finite()) {
            let mut state = obj.downcast_mut::<Context2D>().unwrap();
            let matrix = state.paint.transform;
            state.path.command(name, matrix, values);
        }
        return Ok(JsValue::undefined());
    }
    let rule = args.get_or_undefined(0);
    let even_odd = if rule.is_undefined() {
        false
    } else {
        match rule.to_string(cx)?.to_std_string_lossy().as_str() {
            "nonzero" => false,
            "evenodd" => true,
            _ => return Err(invalid("Expected a CanvasFillRule")),
        }
    };
    let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
    let (w, h) = (dimension(&canvas, "width"), dimension(&canvas, "height"));
    if w == 0 || h == 0 {
        return Ok(JsValue::undefined());
    }
    if !pixels::fits(w, h) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    let mut state = obj.downcast_mut::<Context2D>().unwrap();
    if name == "fill" && state.path.contours.iter().all(|p| p.len() < 3) {
        return Ok(JsValue::undefined());
    }
    let bounds = if name == "clip" {
        [0, 0, w as usize, h as usize]
    } else {
        state.path.bounds(w, h)
    };
    let mut mask = state.path.mask(bounds, even_odd);
    if name == "clip" {
        if let Some(old) = &state.paint.clip {
            for (v, prev) in mask.iter_mut().zip(old.iter()) {
                *v &= *prev;
            }
        }
        state.paint.clip = Some(mask.into());
    } else {
        let mut style = state.paint.clone();
        // The mask is in device coordinates. A gradient or pattern uses the
        // current user space, even for a path built before a transform.
        let [a, b, c, d, e, f] = style.transform;
        let det = a * d - b * c;
        if det == 0. || !det.is_finite() {
            return Ok(JsValue::undefined());
        }
        let brush = style.fill.prepare(style.smooth);
        style.transform = paint::IDENTITY;
        let dest = state.pixels.get_or_insert_with(|| style.blank(w, h));
        let [left, top, width, height] = bounds;
        style.render(
            dest,
            paint::Area::new(left as f64, top as f64, width as f64, height as f64),
            |x, y| {
                (mask[(y as usize - top) * width + x as usize - left] != 0).then(|| {
                    let (u, v) = (x - e, y - f);
                    brush.sample((d * u - c * v) / det, (a * v - b * u) / det)
                })
            },
        );
        state.dirty = true;
    }
    Ok(JsValue::undefined())
}

// Blink CanonicalizeAngle and AdjustEndAngle, including the historical
// full turn for arc(..., 0, 2*Math.PI, true). See upstream/NOTICES.
pub(super) fn angles(start: f32, end: f32, ccw: bool) -> (f32, f32) {
    use std::f32::consts::TAU;
    let mut a = start % TAU;
    if a < 0. {
        a += TAU;
        if a >= TAU {
            a -= TAU;
        }
    }
    let b = end + (a - start);
    let end = if !ccw && b - a >= TAU {
        a + TAU
    } else if ccw && a - b >= TAU {
        a - TAU
    } else if !ccw && a > b {
        a + (TAU - (a - b) % TAU)
    } else if ccw && a < b {
        a - (TAU - (b - a) % TAU)
    } else {
        b
    };
    (a, end)
}
fn arc(obj: &JsObject, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let raw = numbers::<5>(args, cx)?;
    let ccw = args.get_or_undefined(5).to_boolean();
    if !raw.iter().all(|x| x.is_finite()) {
        return Ok(JsValue::undefined());
    }
    let [x, y, r, start, end] = raw.map(|n| n.clamp(f32::MIN as f64, f32::MAX as f64) as f32);
    if r < 0. {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    let mut state = obj.downcast_mut::<Context2D>().unwrap();
    let m = state.paint.transform;
    if matrix::inverse(m).is_none() {
        return Ok(JsValue::undefined());
    }
    let (first, last) = if r == 0. || start == end {
        (start, start)
    } else {
        angles(start, end, ccw)
    };
    if !last.is_finite() {
        return Ok(JsValue::undefined());
    }
    // Flatten in device space, targeting 1/8 pixel chord error. Bound
    // work for paths with very large radii or transforms.
    let radius = f64::from(r) * m[..4].iter().map(|v| v * v).sum::<f64>().sqrt();
    let sweep = f64::from(last - first);
    let steps = (sweep.abs() * radius.sqrt()).ceil().clamp(1., 4096.) as usize;
    for i in 0..=if sweep == 0. { 0 } else { steps } {
        let t = f64::from(first) + sweep * i as f64 / steps as f64;
        let (sin, cos) = t.sin_cos();
        state.path.command(
            "lineTo",
            m,
            [
                f64::from(x) + f64::from(r) * cos,
                f64::from(y) + f64::from(r) * sin,
                0.,
                0.,
            ],
        );
    }
    Ok(JsValue::undefined())
}
