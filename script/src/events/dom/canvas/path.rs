// Blink CanvasPath, Path2D and Canvas2DRecorderContext path consumers.
// See upstream/NOTICES. A saved drawing state never owns the current path.
mod bindings;
mod curves;
mod raster;
use super::*;
pub(super) use bindings::{DomPoint, Path2D};
pub(super) use curves::Path;
use raster::Contours;
use tiny_skia_path as sk;

type Affine = [f64; 6];
type Point = [f64; 2];
fn narrow(n: f64) -> f32 {
    n.clamp(f32::MIN as f64, f32::MAX as f64) as f32
}
fn scalar(n: f64) -> f64 {
    f64::from(narrow(n))
}
enum Command {
    Begin,
    Close,
    Move(Point),
    Line(Point),
    Quad([f64; 4]),
    Cubic([f64; 6]),
    ArcTo([f64; 5]),
    Ellipse([f64; 7], bool),
    Rect([f64; 4]),
    Rounded([f64; 4], [Point; 4]),
}

fn rule(v: &JsValue, cx: &mut Context) -> JsResult<bool> {
    if v.is_undefined() {
        return Ok(false);
    }
    match v.to_string(cx)?.to_std_string_lossy().as_str() {
        "nonzero" => Ok(false),
        "evenodd" => Ok(true),
        _ => Err(invalid("Expected a CanvasFillRule")),
    }
}
pub(super) fn invoke(
    name: &str,
    obj: &JsObject,
    args: &[JsValue],
    cx: &mut Context,
) -> JsResult<JsValue> {
    if matches!(name, "getLineDash" | "setLineDash") {
        return bindings::dash(name, obj, args, cx);
    }
    if !matches!(
        name,
        "stroke" | "strokeRect" | "fill" | "clip" | "isPointInPath" | "isPointInStroke"
    ) {
        if let Some(cmd) = bindings::command(name, args, cx)? {
            let mut state = obj.downcast_mut::<Context2D>().unwrap();
            let m = state.paint.transform;
            state.path.apply(cmd, m);
        }
        return Ok(JsValue::undefined());
    }
    let stroke = matches!(name, "stroke" | "strokeRect" | "isPointInStroke");
    let hit = matches!(name, "isPointInPath" | "isPointInStroke");
    let standalone = args
        .get_or_undefined(0)
        .as_object()
        .filter(|o| o.is::<Path2D>());
    let tail = if standalone.is_some() {
        &args[1..]
    } else {
        args
    };
    if standalone.is_none()
        && ((name == "isPointInPath" && args.len() >= 4)
            || (name == "isPointInStroke" && args.len() >= 3)
            || (name == "stroke" && !args.is_empty())
            || (matches!(name, "fill" | "clip") && args.len() >= 2))
    {
        return Err(invalid("Expected Path2D"));
    }
    let query = if hit {
        numbers::<2>(tail, cx)?
    } else {
        [0.; 2]
    };
    let even_odd = !stroke && rule(tail.get_or_undefined(if hit { 2 } else { 0 }), cx)?;
    let rect = if name == "strokeRect" {
        let values = numbers::<4>(args, cx)?;
        if !values.iter().all(|n| n.is_finite()) || values[2] == 0. && values[3] == 0. {
            return Ok(JsValue::undefined());
        }
        let mut path = Path::default();
        path.apply(Command::Rect(values.map(scalar)), paint::IDENTITY);
        Some(path)
    } else {
        None
    };
    let other = standalone.as_ref().and_then(|o| o.downcast_ref::<Path2D>());
    let local = rect.as_ref().or_else(|| other.as_ref().map(|p| &p.0));
    render(
        obj,
        local,
        Operation {
            stroke,
            clip: name == "clip",
            query: hit.then_some(query),
            even_odd,
            text_scale: None,
        },
        cx,
    )
}
struct Operation {
    stroke: bool,
    clip: bool,
    query: Option<Point>,
    even_odd: bool,
    text_scale: Option<Affine>,
}
pub(super) fn text(
    obj: &JsObject,
    builder: sk::PathBuilder,
    stroke: bool,
    scale: Affine,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let mut path = Path::default();
    path.builder = builder;
    render(
        obj,
        Some(&path),
        Operation {
            stroke,
            clip: false,
            query: None,
            even_odd: false,
            text_scale: Some(scale),
        },
        cx,
    )
}
fn render(
    obj: &JsObject,
    local: Option<&Path>,
    op: Operation,
    cx: &mut Context,
) -> JsResult<JsValue> {
    let Operation {
        stroke,
        clip,
        query,
        even_odd,
        text_scale,
    } = op;
    let hit = query.is_some();
    let query = query.unwrap_or_default();
    let empty = if hit {
        JsValue::from(false)
    } else {
        JsValue::undefined()
    };
    let canvas = obj.downcast_ref::<Context2D>().unwrap().canvas.clone();
    let (w, h) = (dimension(&canvas, "width"), dimension(&canvas, "height"));
    if w == 0 || h == 0 || !query.iter().all(|n| n.is_finite()) {
        return Ok(empty);
    }
    if !pixels::fits(w, h) {
        return Err(event::exception("InvalidStateError", cx)?);
    }
    let mut state = obj.downcast_mut::<Context2D>().unwrap();
    let mut style = state.paint.clone();
    let Some(inv) = matrix::inverse(style.transform) else {
        return Ok(empty);
    };
    if let Some(scale) = text_scale {
        style.concat(scale);
    }
    let path = local.unwrap_or(&state.path);
    let contours = Contours::from_path(path, &style, local.is_some(), stroke, inv);
    if hit {
        return Ok(contours.contains(query, even_odd).into());
    }
    if !clip && contours.contours.iter().all(|p| p.len() < 3) {
        return Ok(empty);
    }
    let bounds = if clip {
        [0, 0, w as usize, h as usize]
    } else {
        contours.bounds(w, h)
    };
    let mut mask = contours.mask(bounds, even_odd, if text_scale.is_some() { 4 } else { 1 });
    if clip {
        if let Some(old) = &state.paint.clip {
            for (v, prev) in mask.iter_mut().zip(old.iter()) {
                *v &= *prev;
            }
        }
        state.paint.clip = Some(mask.into());
    } else {
        // Combine overlapping subpaths before applying global alpha. The
        // brush is evaluated in user space at the time of painting.
        let brush = if stroke { &style.stroke } else { &style.fill }.prepare(style.smooth);
        style.transform = paint::IDENTITY;
        let dest = state.pixels.get_or_insert_with(|| style.blank(w, h));
        let [left, top, width, height] = bounds;
        style.render(
            dest,
            paint::Area::new(left as f64, top as f64, width as f64, height as f64),
            |x, y| {
                let coverage = mask[(y as usize - top) * width + x as usize - left];
                (coverage != 0).then(|| {
                    let [u, v] = curves::map(inv, [x, y]);
                    let mut pixel = brush.sample(u, v);
                    pixel[3] = ((u16::from(pixel[3]) * u16::from(coverage) + 127) / 255) as u8;
                    pixel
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
