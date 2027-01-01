use super::*;
use sk::{LineCap, LineJoin, PathSegment, Stroke, StrokeDash, Transform};

fn transform(m: Affine) -> Transform {
    let [a, b, c, d, e, f] = m.map(narrow);
    Transform::from_row(a, b, c, d, e, f)
}

fn outline(
    source: &Path,
    paint: &paint::Paint,
    local: bool,
    stroke: bool,
    inv: Affine,
) -> Option<sk::Path> {
    let mut path = source.builder.clone().finish()?;
    let matrix = transform(paint.transform);
    if stroke {
        // Stroke width, joins and dashes live in the current user space.
        if !local {
            path = path.transform(transform(inv))?;
        }
        let scale = sk::PathStroker::compute_resolution_scale(&matrix).clamp(0.001, 4096.);
        if !paint.dash.is_empty()
            && let Some(dash) = StrokeDash::new(
                paint.dash.iter().copied().map(narrow).collect(),
                narrow(paint.dash_offset),
            )
        {
            path = path.dash(&dash, scale)?;
        }
        let style = Stroke {
            width: narrow(paint.line_width),
            miter_limit: narrow(paint.miter_limit),
            line_join: match paint.join {
                "round" => LineJoin::Round,
                "bevel" => LineJoin::Bevel,
                _ => LineJoin::Miter,
            },
            line_cap: match paint.cap {
                "square" => LineCap::Square,
                "round" => LineCap::Round,
                _ => LineCap::Butt,
            },
            dash: None,
        };
        path = path.stroke(&style, scale)?;
    }
    if stroke || local {
        path.transform(matrix)
    } else {
        Some(path)
    }
}
#[derive(Default)]
pub(super) struct Contours {
    pub(super) contours: Vec<Vec<Point>>,
}

fn midpoint(a: Point, b: Point) -> Point {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}
// Adaptive de Casteljau subdivision in device space. The deviation from
// the control polygon's linear interpolation bounds the chord error.
fn split(out: &mut Vec<Point>, [a, b, c, d]: [Point; 4], depth: u8) {
    if depth == 12
        || (0..2).all(|i| {
            (3. * b[i] - 2. * a[i] - d[i]).abs() <= 0.06
                && (3. * c[i] - a[i] - 2. * d[i]).abs() <= 0.06
        })
    {
        out.push(d);
        return;
    }
    let ab = midpoint(a, b);
    let bc = midpoint(b, c);
    let cd = midpoint(c, d);
    let l = midpoint(ab, bc);
    let r = midpoint(bc, cd);
    let mid = midpoint(l, r);
    split(out, [a, ab, l, mid], depth + 1);
    split(out, [mid, r, cd, d], depth + 1);
}
impl Contours {
    pub(super) fn from_path(
        source: &Path,
        paint: &paint::Paint,
        local: bool,
        stroke: bool,
        inv: Affine,
    ) -> Self {
        let mut result = Self::default();
        let Some(path) = outline(source, paint, local, stroke, inv) else {
            return result;
        };
        let p = |v: sk::Point| [f64::from(v.x), f64::from(v.y)];
        for seg in path.segments() {
            if let PathSegment::MoveTo(m) = seg {
                result.contours.push(vec![p(m)]);
                continue;
            }
            let Some(out) = result.contours.last_mut() else {
                continue;
            };
            let a = *out.last().unwrap();
            match seg {
                PathSegment::LineTo(b) => out.push(p(b)),
                PathSegment::QuadTo(b, c) => {
                    let b = p(b);
                    let c = p(c);
                    let control = |a: Point| [(a[0] + 2. * b[0]) / 3., (a[1] + 2. * b[1]) / 3.];
                    split(out, [a, control(a), control(c), c], 0);
                }
                PathSegment::CubicTo(b, c, d) => split(out, [a, p(b), p(c), p(d)], 0),
                _ => {}
            }
        }
        result
    }
    pub(super) fn contains(&self, [x, y]: Point, even_odd: bool) -> bool {
        let mut winding = 0i32;
        for contour in self.contours.iter().filter(|p| p.len() >= 2) {
            let [mut u, mut v] = contour[contour.len() - 1];
            for &[a, b] in contour {
                let cross = (a - u) * (y - v) - (b - v) * (x - u);
                if cross == 0.
                    && (u != a || v != b)
                    && x >= u.min(a)
                    && x <= u.max(a)
                    && y >= v.min(b)
                    && y <= v.max(b)
                {
                    return true;
                }
                if v <= y && b > y && cross > 0. {
                    winding += 1
                }
                if v > y && b <= y && cross < 0. {
                    winding -= 1
                }
                [u, v] = [a, b];
            }
        }
        if even_odd {
            winding % 2 != 0
        } else {
            winding != 0
        }
    }
    // Allocate only the visible extent of a filled path. A persistent clip
    // instead uses canvas coordinates so nested masks intersect directly.
    pub(super) fn bounds(&self, w: u32, h: u32) -> [usize; 4] {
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
    pub(super) fn mask(
        &self,
        [left, top, width, height]: [usize; 4],
        even_odd: bool,
        samples: usize,
    ) -> Vec<u8> {
        if width == 0 || height == 0 {
            return Vec::new();
        }
        let mut out = vec![0; width * height];
        let mut hits = Vec::new();
        for (j, row) in out.chunks_exact_mut(width).enumerate() {
            // Accumulate glyph coverage without allocating a supersized bitmap.
            for sy in 0..samples {
                hits.clear();
                let y = (top + j) as f64 + (sy as f64 + 0.5) / samples as f64;
                for points in self.contours.iter().filter(|p| p.len() >= 3) {
                    let [mut x0, mut y0] = points[points.len() - 1];
                    for &[x1, y1] in points {
                        if (y0 <= y) != (y1 <= y) {
                            let x = x0 + (y - y0) / (y1 - y0) * (x1 - x0);
                            let col = (((x - left as f64) * samples as f64 - 0.5).ceil() as usize)
                                .min(width * samples);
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
                        if samples == 1 {
                            row[last..col].fill(255);
                        } else {
                            for x in last..col {
                                row[x / samples] += 1;
                            }
                        }
                    }
                    last = col;
                    winding += delta;
                }
            }
            if samples > 1 {
                let total = samples * samples;
                for alpha in row {
                    *alpha = ((usize::from(*alpha) * 255 + total / 2) / total) as u8;
                }
            }
        }
        out
    }
}
