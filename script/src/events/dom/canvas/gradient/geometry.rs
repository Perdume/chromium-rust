// Blink Gradient::CreateShader and the scalar SkRasterPipeline gradient stages.
// See upstream/NOTICES. All points here are in the user space of the draw call.
#[derive(Clone, Copy)]
pub(in crate::events::dom::canvas) enum Geometry {
    Linear {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
    },
    Circular {
        x: f64,
        y: f64,
        r: f64,
        dr: f64,
    },
    Radial {
        x: f64,
        y: f64,
        r: f64,
        dx: f64,
        dy: f64,
        dr: f64,
    },
    Conic {
        x: f64,
        y: f64,
        sin: f64,
        cos: f64,
    },
    Empty,
}

// xy_to_unit_angle. Use Skia's float coefficients and quadrant reduction.
// In canvas coordinates positive angles increase clockwise.
fn unit_angle(x: f32, y: f32) -> f32 {
    let (ax, ay) = (x.abs(), y.abs());
    let slope = ax.min(ay) / ax.max(ay);
    let s = slope * slope;
    let [a, b, c, d] = [0x3e22_f0a9, 0xbd54_64d4, 0x3cca_d79f, 0xbbe7_2b6f].map(f32::from_bits);
    let mut phi = slope * (a + s * (b + s * (c + s * d)));
    if ax < ay {
        phi = 0.25 - phi;
    }
    if x < 0. {
        phi = 0.5 - phi;
    }
    if y < 0. {
        phi = 1. - phi;
    }
    if phi.is_nan() { 0. } else { phi }
}
fn radius(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}
fn strip(x: f32, y: f32, r2: f32) -> f32 {
    x + (r2 - y * y).sqrt()
}

impl Geometry {
    pub(super) fn linear([x, y, x1, y1]: [f64; 4]) -> Self {
        let (dx, dy) = (x1 - x, y1 - y);
        let length2 = dx * dx + dy * dy;
        if length2 == 0. {
            return Self::Empty;
        }
        Self::Linear {
            x,
            y,
            dx: dx / length2,
            dy: dy / length2,
        }
    }
    pub(super) fn radial([x, y, r, x1, y1, r1]: [f64; 6]) -> Self {
        let (dx, dy, dr) = (x1 - x, y1 - y, r1 - r);
        if dx == 0. && dy == 0. {
            if dr == 0. {
                return Self::Empty;
            }
            return Self::Circular { x, y, r, dr };
        }
        Self::Radial {
            x,
            y,
            r,
            dx,
            dy,
            dr,
        }
    }
    pub(super) fn conic([angle, x, y]: [f64; 3]) -> Self {
        let rotation = ((angle as f32).to_degrees() + 90.) - 90.;
        // Exact quarter turns put the seam on the positive x axis in
        // gradient space. A residual negative sine would select the last stop.
        let (sin, cos) = match rotation.rem_euclid(360.) {
            0. => (0., 1.),
            90. => (1., 0.),
            180. => (0., -1.),
            270. => (-1., 0.),
            _ => f64::from(rotation).to_radians().sin_cos(),
        };
        Self::Conic { x, y, sin, cos }
    }
    pub(super) fn offset(self, px: f64, py: f64) -> Option<f32> {
        let t = match self {
            Self::Empty => return None,
            Self::Linear { x, y, dx, dy } => ((px - x) * dx + (py - y) * dy) as f32,
            Self::Conic { x, y, sin, cos } => {
                let (u, v) = (px - x, py - y);
                unit_angle((cos * u + sin * v) as f32, (cos * v - sin * u) as f32)
            }
            Self::Circular { x, y, r, dr } => {
                let scale = r.max(r + dr);
                let dist = radius(((px - x) / scale) as f32, ((py - y) / scale) as f32);
                ((f64::from(dist) * scale - r) / dr) as f32
            }
            Self::Radial {
                x,
                y,
                r,
                dx,
                dy,
                dr,
            } => {
                let (u, v) = (px - x, py - y);
                let length2 = dx * dx + dy * dy;
                let projection = u * dx + v * dy;
                if dr == 0. {
                    let along = projection / length2;
                    let cross = (v * dx - u * dy) / length2;
                    strip(along as f32, cross as f32, (r * r / length2) as f32)
                } else {
                    // The two-point cone satisfies |P-C(t)|² = r(t)².
                    // Choose the last covering circle with a positive radius.
                    // Clamp the color only after excluding uncovered pixels.
                    let a = length2 - dr * dr;
                    let b = projection + r * dr;
                    let c = u * u + v * v - r * r;
                    let valid = |t: f64| t.is_finite() && r + t * dr > 0.;
                    let t = if a == 0. {
                        let t = c / (2. * b);
                        valid(t).then_some(t)?
                    } else {
                        let disc = b * b - a * c;
                        if disc < 0. {
                            return None;
                        }
                        let q = b + disc.sqrt().copysign(b);
                        let first = q / a;
                        let second = if q == 0. { first } else { c / q };
                        [first, second]
                            .into_iter()
                            .filter(|t| valid(*t))
                            .reduce(f64::max)?
                    };
                    t as f32
                }
            }
        };
        (!t.is_nan()).then_some(t)
    }
}

#[test]
#[ignore = "requires upstream/compare-gradient.sh"]
fn gradient_vectors() {
    use std::io::Read;
    let mut input = std::io::BufReader::new(
        std::fs::File::open(std::env::var("GRADIENT_VECTORS").unwrap()).unwrap(),
    );
    let mut bytes = [0; 64];
    let black = super::colors::parse("black").unwrap();
    for i in 0..100000 {
        input.read_exact(&mut bytes).unwrap();
        let f = bytes.as_chunks::<4>().0;
        let get = |k: usize| f32::from_ne_bytes(f[k]);
        let (x, y) = (get(0), get(1));
        assert_eq!(unit_angle(x, y).to_bits(), get(3).to_bits(), "angle {i}");
        assert_eq!(radius(x, y).to_bits(), get(4).to_bits(), "radius {i}");
        let t = strip(x, y, get(2));
        assert!(
            t.to_bits() == get(5).to_bits() || (t.is_nan() && get(5).is_nan()),
            "strip {i}"
        );
        let mut stops: [_; 8] = std::array::from_fn(|j| {
            let mut color = black;
            color.value.components[0] = j as f32 / 255.;
            (get(6 + j), color)
        });
        assert_eq!(
            super::Ramp::new(&mut stops).sample(get(14))[0],
            get(15) as u8,
            "stop {i}"
        );
    }
    assert_eq!(input.read(&mut bytes).unwrap(), 0);
    println!("Blink and Skia matched 100000 gradient angle, radius, strip and repeated stop cases");
}
