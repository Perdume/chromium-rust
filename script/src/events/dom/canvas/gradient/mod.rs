// CanvasGradient and Gradient::SortStopsIfNecessary. See upstream/NOTICES.
mod colors;
mod geometry;

use super::*;
use color::{ColorSpaceTag, HueDirection, UnpremultipliedInterpolator};
use geometry::Geometry;
use image::Rgba;
use std::rc::Rc;

// A saved style references the original JS object, including subsequent changes.
#[derive(Clone, Trace, Finalize)]
pub(super) enum Style {
    Solid([u8; 4]),
    Gradient(JsObject),
    Pattern(JsObject),
}
impl Style {
    pub(super) fn from_value(v: &JsValue, cx: &mut Context) -> JsResult<Option<Self>> {
        if let Some(o) = v.as_object().filter(|o| o.is::<Gradient>()) {
            return Ok(Some(Self::Gradient(o)));
        }
        if let Some(o) = v.as_object().filter(|o| o.is::<pattern::Pattern>()) {
            return Ok(Some(Self::Pattern(o)));
        }
        let text = v.to_string(cx)?.to_std_string_lossy();
        Ok(colors::parse(&text).map(|c| Self::Solid(colors::rgba(c.value))))
    }
    pub(super) fn value(&self) -> JsValue {
        let [r, g, b, a] = match self {
            Self::Pattern(o) | Self::Gradient(o) => return o.clone().into(),
            Self::Solid(c) => *c,
        };
        let css = if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            let alpha = (f64::from(a) * 1000. / 255.).round() / 1000.;
            format!("rgba({r}, {g}, {b}, {alpha})")
        };
        JsString::from(css).into()
    }
    pub(super) fn prepare(&self, smooth: bool) -> Brush {
        match self {
            Self::Pattern(o) => Brush::Pattern(
                o.downcast_ref::<pattern::Pattern>()
                    .unwrap()
                    .prepare(smooth),
            ),
            Self::Solid(c) => Brush::Solid(Rgba(*c)),
            Self::Gradient(o) => {
                let mut gradient = o.downcast_mut::<Gradient>().unwrap();
                Brush::Gradient(gradient.geometry, gradient.ramp())
            }
        }
    }
}

pub(super) enum Brush {
    Solid(Rgba<u8>),
    Pattern(pattern::Tile),
    Gradient(Geometry, Rc<Ramp>),
}
impl Brush {
    pub(super) fn sample(&self, x: f64, y: f64) -> Rgba<u8> {
        match self {
            Self::Solid(c) => *c,
            Self::Pattern(tile) => tile.sample(x, y),
            Self::Gradient(shape, ramp) => {
                shape.offset(x, y).map_or(Rgba([0; 4]), |t| ramp.sample(t))
            }
        }
    }
}
struct Segment {
    start: f32,
    end: f32,
    interpolation: UnpremultipliedInterpolator,
}
pub(super) struct Ramp {
    first: Rgba<u8>,
    last: Rgba<u8>,
    segments: Vec<Segment>,
}
impl Ramp {
    fn new(stops: &mut [(f32, colors::Color)]) -> Self {
        stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let space = if stops.iter().any(|s| s.1.modern) {
            ColorSpaceTag::Oklab
        } else {
            ColorSpaceTag::Srgb
        };
        let segments = stops
            .windows(2)
            .map(|pair| {
                let [(start, left), (end, right)] = pair else {
                    unreachable!()
                };
                Segment {
                    start: *start,
                    end: *end,
                    interpolation: left.value.interpolate_unpremultiplied(
                        right.value,
                        space,
                        HueDirection::Shorter,
                    ),
                }
            })
            .collect();
        let endpoint = |s: &(f32, colors::Color)| Rgba(colors::rgba(s.1.value));
        Self {
            first: stops.first().map_or(Rgba([0; 4]), endpoint),
            last: stops.last().map_or(Rgba([0; 4]), endpoint),
            segments,
        }
    }
    fn sample(&self, t: f32) -> Rgba<u8> {
        // Pad both ends. At a repeated offset, skip every zero-length
        // segment and interpolate from the last stop at that position.
        let i = self.segments.partition_point(|s| s.end <= t);
        let Some(segment) = self.segments.get(i) else {
            return self.last;
        };
        if t < segment.start {
            return self.first;
        }
        let u = (t - segment.start) / (segment.end - segment.start);
        Rgba(colors::rgba(segment.interpolation.eval(u)))
    }
}
#[derive(Trace, Finalize, JsData)]
pub(super) struct Gradient {
    #[unsafe_ignore_trace]
    geometry: Geometry,
    #[unsafe_ignore_trace]
    stops: Vec<(f32, colors::Color)>,
    #[unsafe_ignore_trace]
    cache: Option<Rc<Ramp>>,
}
impl Gradient {
    fn ramp(&mut self) -> Rc<Ramp> {
        self.cache
            .get_or_insert_with(|| Rc::new(Ramp::new(&mut self.stops)))
            .clone()
    }
}
fn finite(v: &JsValue, cx: &mut Context) -> JsResult<f64> {
    let n = v.to_number(cx)?;
    if !n.is_finite() {
        return Err(invalid("Expected a finite double"));
    }
    Ok(n)
}
fn add_stop(this: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let obj = this
        .as_object()
        .filter(|o| o.is::<Gradient>())
        .ok_or_else(|| invalid("Expected CanvasGradient"))?;
    if args.len() < 2 {
        return Err(invalid("Expected offset and color"));
    }
    let offset = finite(&args[0], cx)?;
    let css = args[1].to_string(cx)?.to_std_string_lossy();
    if !(0.0..=1.).contains(&offset) {
        return Err(event::exception("IndexSizeError", cx)?);
    }
    let Some(color) = colors::parse(&css) else {
        return Err(event::exception("SyntaxError", cx)?);
    };
    let mut gradient = obj.downcast_mut::<Gradient>().unwrap();
    gradient.stops.push((offset as f32, color));
    gradient.cache = None;
    Ok(JsValue::undefined())
}
impl Class for Gradient {
    const NAME: &'static str = "CanvasGradient";
    const ATTRIBUTES: Attribute = Attribute::WRITABLE.union(Attribute::CONFIGURABLE);
    fn data_constructor(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<Self> {
        Err(invalid("Illegal constructor"))
    }
    fn init(class: &mut ClassBuilder<'_>) -> JsResult<()> {
        class.property(
            JsSymbol::to_string_tag(),
            JsString::from(Self::NAME),
            Attribute::CONFIGURABLE,
        );
        class.method(
            js_string!("addColorStop"),
            2,
            NativeFunction::from_fn_ptr(add_stop),
        );
        Ok(())
    }
}
fn coords<const N: usize>(args: &[JsValue], cx: &mut Context) -> JsResult<[f64; N]> {
    if args.len() < N {
        return Err(invalid("Not enough gradient arguments"));
    }
    let mut out = [0.; N];
    for (slot, v) in out.iter_mut().zip(args) {
        *slot = finite(v, cx)?;
    }
    Ok(out)
}
fn narrow(v: f64) -> f64 {
    f64::from(v.clamp(f32::MIN as f64, f32::MAX as f64) as f32)
}
pub(super) fn create(name: &str, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let geometry = match name {
        "createLinearGradient" => Geometry::linear(coords(args, cx)?.map(narrow)),
        "createRadialGradient" => {
            let points = coords::<6>(args, cx)?;
            if points[2] < 0. || points[5] < 0. {
                return Err(event::exception("IndexSizeError", cx)?);
            }
            Geometry::radial(points.map(narrow))
        }
        "createConicGradient" => Geometry::conic(coords(args, cx)?.map(narrow)),
        _ => unreachable!(),
    };
    Ok(Gradient::from_data(
        Gradient {
            geometry,
            stops: Vec::new(),
            cache: None,
        },
        cx,
    )?
    .into())
}
