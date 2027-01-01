// Canvas2DRecorderContext state and Porter-Duff operators. See upstream/NOTICES.
use image::{Rgba, RgbaImage};

use super::gradient::Style;
use boa_gc::{Finalize, Trace};
#[derive(Clone, Trace, Finalize)]
pub(super) struct Paint {
    pub opaque: bool,
    #[unsafe_ignore_trace]
    pub clip: Option<std::rc::Rc<[u8]>>,
    pub fill: Style,
    pub stroke: Style,
    pub line_width: f64,
    pub alpha: f64,
    pub smooth: bool,
    #[unsafe_ignore_trace]
    pub mode: &'static str,
    pub transform: [f64; 6],
}

pub(super) const IDENTITY: [f64; 6] = [1., 0., 0., 1., 0., 0.];
pub(super) const MODES: [&str; 12] = [
    "clear",
    "copy",
    "source-over",
    "source-in",
    "source-out",
    "source-atop",
    "destination-over",
    "destination-in",
    "destination-out",
    "destination-atop",
    "xor",
    "lighter",
];
impl Paint {
    pub fn new(opaque: bool) -> Self {
        Self {
            opaque,
            clip: None,
            fill: Style::Solid([0, 0, 0, 255]),
            stroke: Style::Solid([0, 0, 0, 255]),
            line_width: 1.,
            alpha: 1.,
            smooth: true,
            mode: "source-over",
            transform: IDENTITY,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}
impl Area {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            left: x.min(x + w),
            top: y.min(y + h),
            right: x.max(x + w),
            bottom: y.max(y + h),
        }
    }
    fn expand(self, r: f64) -> Self {
        Self {
            left: self.left - r,
            top: self.top - r,
            right: self.right + r,
            bottom: self.bottom + r,
        }
    }
    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

impl Paint {
    pub fn clear_color(&self) -> Rgba<u8> {
        Rgba([0, 0, 0, if self.opaque { 255 } else { 0 }])
    }
    pub fn blank(&self, w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_pixel(w, h, self.clear_color())
    }
    pub fn concat(&mut self, [a, b, c, d, e, f]: [f64; 6]) {
        let [xx, yx, xy, yy, x, y] = self.transform;
        self.transform = [
            xx * a + xy * b,
            yx * a + yy * b,
            xx * c + xy * d,
            yx * c + yy * d,
            xx * e + xy * f + x,
            yx * e + yy * f + y,
        ];
    }
    fn composite(&self, src: Rgba<u8>, dest: &mut Rgba<u8>) {
        let s = f64::from(src[3]) * self.alpha / 255.;
        let d = f64::from(dest[3]) / 255.;
        if self.mode == "source-over" {
            if s == 0. {
                return;
            }
            if s == 1. {
                *dest = src;
                return;
            }
        }
        let (fs, fd) = match self.mode {
            "clear" => (0., 0.),
            "copy" => (1., 0.),
            "source-over" => (1., 1. - s),
            "source-in" => (d, 0.),
            "source-out" => (1. - d, 0.),
            "source-atop" => (d, 1. - s),
            "destination-over" => (1. - d, 1.),
            "destination-in" => (0., s),
            "destination-out" => (0., 1. - s),
            "destination-atop" => (1. - d, s),
            "xor" => (1. - d, 1. - s),
            "lighter" => (1., 1.),
            _ => unreachable!(),
        };
        let (a, b) = (s * fs, d * fd);
        let alpha = if self.opaque { 1. } else { (a + b).min(1.) };
        if alpha * 255. < 0.5 {
            *dest = Rgba([0; 4]);
            return;
        }
        for i in 0..3 {
            dest[i] = ((a * f64::from(src[i]) + b * f64::from(dest[i])) / alpha).round() as u8;
        }
        dest[3] = (alpha * 255.).round() as u8;
    }

    // Project the four corners, then inverse-map covered pixel centers.
    // Source-in/out, destination-in/atop and copy also replace pixels
    // where the source is transparent outside the primitive.
    pub fn render(
        &self,
        dest: &mut RgbaImage,
        area: Area,
        sample: impl Fn(f64, f64) -> Option<Rgba<u8>>,
    ) {
        let [a, b, c, d, e, f] = self.transform;
        let det = a * d - b * c;
        if det == 0. || !det.is_finite() || !e.is_finite() || !f.is_finite() {
            return;
        }
        let full = matches!(
            self.mode,
            "copy" | "source-in" | "source-out" | "destination-in" | "destination-atop"
        );
        let bounds = |u: f64, v: f64, t: f64, max: u32| {
            if full {
                return 0..max;
            }
            let (l, r) = (area.left * u, area.right * u);
            let (top, bottom) = (area.top * v, area.bottom * v);
            let lo = (l.min(r) + top.min(bottom) + t).floor();
            let hi = (l.max(r) + top.max(bottom) + t).ceil();
            lo as u32..(hi as u32).min(max)
        };
        let columns = bounds(a, c, e, dest.width());
        for j in bounds(b, d, f, dest.height()) {
            let dy = f64::from(j) + 0.5 - f;
            for i in columns.clone() {
                if self
                    .clip
                    .as_ref()
                    .is_some_and(|mask| mask[(j * dest.width() + i) as usize] == 0)
                {
                    continue;
                }
                let dx = f64::from(i) + 0.5 - e;
                let (x, y) = ((d * dx - c * dy) / det, (a * dy - b * dx) / det);
                let src = if area.contains(x, y) {
                    sample(x, y)
                } else {
                    None
                };
                if let Some(pixel) = src {
                    self.composite(pixel, dest.get_pixel_mut(i, j));
                } else if full {
                    dest.put_pixel(i, j, self.clear_color());
                }
            }
        }
    }
    pub fn rectangle(mut self, dest: &mut RgbaImage, name: &str, [x, y, w, h]: [f64; 4]) {
        let area = Area::new(x, y, w, h);
        if name == "strokeRect" {
            let radius = self.line_width / 2.;
            let inside = area.expand(-radius);
            let brush = self.stroke.prepare();
            self.render(dest, area.expand(radius), |x, y| {
                (!inside.contains(x, y)).then(|| brush.sample(x, y))
            });
        } else if name == "clearRect" {
            self.mode = "clear";
            self.render(dest, area, |_, _| Some(Rgba([0; 4])));
        } else {
            let brush = self.fill.prepare();
            self.render(dest, area, |x, y| Some(brush.sample(x, y)));
        }
    }
}
