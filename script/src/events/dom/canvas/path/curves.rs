// CanvasPath and SkPathBuilder::arcTo. The context stores device-space
// segments, while standalone Path2D objects keep local coordinates.
use super::*;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

pub(super) fn map([a, b, c, d, e, f]: Affine, [x, y]: Point) -> Point {
    [x * a + y * c + e, x * b + y * d + f]
}

#[derive(Default, Clone)]
pub(in crate::events::dom::canvas) struct Path {
    pub(super) builder: sk::PathBuilder,
    current: Option<Point>,
    start: Option<Point>,
}

// The path backend checks that (right - left) fits f32 even when
// coordinates on opposite sides both approach the finite limit.
fn coordinate(n: f64) -> f32 {
    let limit = (f32::MAX * 0.5).next_down();
    narrow(n).clamp(-limit, limit)
}

impl Path {
    pub(super) fn begin(&mut self, p: Point) {
        let [x, y] = p.map(coordinate);
        self.builder.move_to(x, y);
        self.current = Some(p);
        self.start = Some(p);
    }
    fn ensure(&mut self, p: Point) {
        if self.current.is_none() {
            self.begin(p);
        }
    }
    fn line(&mut self, p: Point) {
        self.ensure(p);
        if self.current == Some(p) {
            return;
        }
        let [x, y] = p.map(coordinate);
        self.builder.line_to(x, y);
        self.current = Some(p);
    }
    fn quad(&mut self, c: Point, p: Point) {
        self.ensure(c);
        if self.current == Some(c) && c == p {
            return;
        }
        let [cx, cy] = c.map(coordinate);
        let [x, y] = p.map(coordinate);
        self.builder.quad_to(cx, cy, x, y);
        self.current = Some(p);
    }
    fn cubic(&mut self, c: Point, d: Point, p: Point) {
        self.ensure(c);
        if self.current == Some(c) && c == d && d == p {
            return;
        }
        let [cx, cy] = c.map(coordinate);
        let [dx, dy] = d.map(coordinate);
        let [x, y] = p.map(coordinate);
        self.builder.cubic_to(cx, cy, dx, dy, x, y);
        self.current = Some(p);
    }
    fn close(&mut self) {
        if self.builder.len() <= 1 {
            return;
        }
        self.builder.close();
        self.current = self.start;
    }
    pub(super) fn append(&mut self, other: &Self, m: Affine) {
        use sk::PathSegment::*;
        let p = |pt: sk::Point| map(m, [pt.x.into(), pt.y.into()]);
        if let Some(path) = other.builder.clone().finish() {
            for seg in path.segments() {
                match seg {
                    MoveTo(a) => self.begin(p(a)),
                    LineTo(a) => self.line(p(a)),
                    QuadTo(a, b) => self.quad(p(a), p(b)),
                    CubicTo(a, b, c) => self.cubic(p(a), p(b), p(c)),
                    Close => self.close(),
                }
            }
        } else if let Some(last) = other.current {
            self.begin(map(m, last))
        }
    }
    pub(super) fn svg(s: &str) -> Self {
        use svgtypes::SimplePathSegment::*;
        let mut path = Self::default();
        for seg in svgtypes::SimplifyingPathParser::from(s).map_while(Result::ok) {
            match seg {
                MoveTo { x, y } => path.begin([x, y]),
                LineTo { x, y } => path.line([x, y]),
                Quadratic { x1, y1, x, y } => path.quad([x1, y1], [x, y]),
                CurveTo {
                    x1,
                    y1,
                    x2,
                    y2,
                    x,
                    y,
                } => path.cubic([x1, y1], [x2, y2], [x, y]),
                ClosePath => path.close(),
            }
        }
        path
    }
    pub(super) fn apply(&mut self, cmd: Command, m: Affine) {
        let p = |x, y| map(m, [x, y]);
        match cmd {
            Command::Begin => *self = Self::default(),
            Command::Close => self.close(),
            Command::Move([x, y]) => self.begin(p(x, y)),
            Command::Line([x, y]) => self.line(p(x, y)),
            Command::Quad([a, b, x, y]) => self.quad(p(a, b), p(x, y)),
            Command::Cubic([a, b, c, d, x, y]) => self.cubic(p(a, b), p(c, d), p(x, y)),
            Command::Rect([x, y, w, h]) => {
                if matrix::inverse(m).is_none() {
                    return;
                }
                self.begin(p(x, y));
                self.line(p(x + w, y));
                self.line(p(x + w, y + h));
                self.line(p(x, y + h));
                self.close();
            }
            Command::Rounded(rect, radii) => self.rounded(m, rect, radii),
            Command::ArcTo([x, y, u, v, r]) => self.tangent(m, [x, y], [u, v], r),
            Command::Ellipse([x, y, rx, ry, rot, first, last], ccw) => {
                if matrix::inverse(m).is_none() {
                    return;
                }
                let (s, c) = rot.sin_cos();
                let ellipse = matrix::multiply(m, [rx * c, rx * s, -ry * s, ry * c, x, y]);
                let (a, b) = angles(first as f32, last as f32, ccw);
                if !b.is_finite() {
                    return;
                }
                let (a, b) = (f64::from(a), f64::from(b));
                if rx == 0. || ry == 0. || a == b {
                    self.degenerate(ellipse, a, b, ccw);
                } else {
                    self.sweep(ellipse, a, b - a);
                }
            }
        }
    }
    fn connect(&mut self, p: Point) {
        if self.current.is_none() {
            self.begin(p)
        } else if self.current != Some(p) {
            self.line(p)
        }
    }
    // An ellipse with a zero radius still traces the extrema of its
    // surviving axis. Split at quarter turns as Blink's DegenerateEllipse.
    fn degenerate(&mut self, m: Affine, a: f64, b: f64, ccw: bool) {
        let point = |t: f64| map(m, [t.cos(), t.sin()]);
        self.connect(point(a));
        if a == b || m[..4] == [0.; 4] {
            return;
        }
        let step = std::f32::consts::FRAC_PI_2;
        let mut angle = a as f32 - (a as f32) % step;
        if !ccw {
            angle += step
        }
        while if ccw {
            angle > b as f32
        } else {
            angle < b as f32
        } {
            self.line(point(angle.into()));
            angle += if ccw { -step } else { step };
        }
        self.line(point(b));
    }
    // Approximate a unit circular arc with tangent-continuous cubics,
    // then map the controls through the full affine ellipse transform.
    fn sweep(&mut self, m: Affine, a: f64, delta: f64) {
        let n = (delta.abs() / FRAC_PI_4).ceil().clamp(1., 9.) as usize;
        let step = delta / n as f64;
        let k = 4. / 3. * (step * 0.25).tan();
        let at = |t: f64, f: f64| {
            let (s, c) = t.sin_cos();
            map(m, [c - f * s, s + f * c])
        };
        self.connect(at(a, 0.));
        for i in 0..n {
            let start = a + step * i as f64;
            let end = a + step * (i + 1) as f64;
            self.cubic(at(start, k), at(end, -k), at(end, 0.));
        }
    }
    // Split Skia's rational quadratic at its midpoint until the angle
    // is at most 45 degrees. Preserve the endpoint tangents when mapping
    // each resulting circular span to a cubic.
    fn conic(&mut self, start: Point, control: Point, end: Point, weight: f64) {
        let toward = |p: Point, k: f64| std::array::from_fn(|i| p[i] + k * (control[i] - p[i]));
        if weight < 0.9238795 {
            let k = weight / (1. + weight);
            let left = toward(start, k);
            let right = toward(end, k);
            let middle = std::array::from_fn(|i| (left[i] + right[i]) * 0.5);
            let w = ((1. + weight) * 0.5).sqrt();
            self.conic(start, left, middle, w);
            self.conic(middle, right, end, w);
        } else {
            let k = 4. * weight / (3. * (1. + weight));
            self.cubic(toward(start, k), toward(end, k), end);
        }
    }
    fn tangent(&mut self, m: Affine, p: Point, q: Point, r: f64) {
        if let Some(current) = self.current
            && let Some(inv) = matrix::inverse(m)
            && let Some([x, y, u, v, w]) = arc_geometry(map(inv, current), p, q, r)
        {
            let start = map(m, [x.into(), y.into()]);
            let end = map(m, [u.into(), v.into()]);
            self.connect(start);
            self.conic(start, map(m, p), end, w.into());
        } else {
            self.connect(map(m, p))
        }
    }
    fn rounded(&mut self, m: Affine, [x, y, w, h]: [f64; 4], mut radii: [Point; 4]) {
        if w == 0. || h == 0. {
            self.apply(Command::Rect([x, y, w, h]), m);
            return;
        }
        // Scaling the unit axes by the signs mirrors both the corners and
        // winding. Use a common shrink factor when adjacent radii overlap.
        let tr = matrix::multiply(m, [w.signum(), 0., 0., h.signum(), x, y]);
        let (width, height) = (w.abs(), h.abs());
        constrain(width as f32, height as f32, &mut radii);
        self.begin(map(tr, [radii[0][0], 0.]));
        for (i, cx, cy, sign_x, sign_y) in [
            (1, width, 0., -1., 1.),
            (2, width, height, -1., -1.),
            (3, 0., height, 1., -1.),
            (0, 0., 0., 1., 1.),
        ] {
            let [rx, ry] = radii[i];
            if rx == 0. || ry == 0. {
                self.line(map(tr, [cx, cy]));
                continue;
            }
            let arc = matrix::multiply(tr, [rx, 0., 0., ry, cx + rx * sign_x, cy + ry * sign_y]);
            self.sweep(arc, (i as f64 - 2.) * FRAC_PI_2, FRAC_PI_2);
        }
        self.close();
        self.begin(map(m, [x + w.min(0.), y + h.min(0.)]));
    }
}

// FloatRoundedRect::ConstrainRadii and Radii::Scale use single precision.
fn constrain(width: f32, height: f32, radii: &mut [Point; 4]) {
    let [tl, tr, br, bl] = radii.map(|p| p.map(narrow));
    let horizontal = (tl[0] + tr[0]).max(bl[0] + br[0]);
    let vertical = (tl[1] + bl[1]).max(tr[1] + br[1]);
    let mut factor = 1f32;
    if horizontal > width {
        factor = factor.min(width / horizontal)
    }
    if vertical > height {
        factor = factor.min(height / vertical)
    }
    if factor < 1. {
        for pair in radii {
            let [x, y] = pair.map(|n| f64::from(narrow(n) * factor));
            *pair = if x == 0. || y == 0. { [0.; 2] } else { [x, y] };
        }
    }
}

// SkPathBuilder::arcTo. The differences are floats before normalization.
// The outgoing vector is converted back to SkVector before setLength.
fn arc_geometry(start: Point, p: Point, q: Point, r: f64) -> Option<[f32; 5]> {
    let unit = |[x, y]: Point, [u, v]: Point| {
        let dx = f64::from(narrow(u) - narrow(x));
        let dy = f64::from(narrow(v) - narrow(y));
        let len = (dx * dx + dy * dy).sqrt();
        [dx / len, dy / len]
    };
    let [a, b] = unit(start, p);
    let [c, d] = unit(p, q);
    let dot = a * c + b * d;
    let cross = a * d - b * c;
    if r == 0. || !cross.is_finite() || (cross as f32).abs() <= 1. / 4096. {
        return None;
    }
    let dist = f64::from((r * (1. - dot) / cross).abs() as f32);
    if !dist.is_finite() {
        return None;
    }
    let (u, v) = (scalar(c), scalar(d));
    let scale = dist / (u * u + v * v).sqrt();
    let weight = (((1. + dot) * 0.5) as f32).sqrt();
    Some([
        (p[0] - dist * a) as f32,
        (p[1] - dist * b) as f32,
        narrow(p[0]) + (u * scale) as f32,
        narrow(p[1]) + (v * scale) as f32,
        weight,
    ])
}

#[test]
#[ignore = "requires upstream/compare-path.sh"]
fn skia_tangents() {
    let data = std::fs::read(std::env::var("SKIA_PATH_VECTORS").unwrap()).unwrap();
    assert_eq!(data.len(), 100000 * 48);
    for (i, row) in data.as_chunks::<48>().0.iter().enumerate() {
        let f: [f32; 12] =
            std::array::from_fn(|j| f32::from_ne_bytes(row[4 * j..4 * j + 4].try_into().unwrap()));
        let p = |k: usize| [f64::from(f[k]), f64::from(f[k + 1])];
        let got =
            arc_geometry(p(0), p(2), p(4), f64::from(f[6])).unwrap_or([f[2], f[3], 0., 0., 0.]);
        assert_eq!(got, f[7..], "{i}: {f:?}");
    }
    println!("Skia matched 100000 arcTo tangent pairs, degenerate lines and conic weights");
}
