// FloatRoundedRect::{ConstrainRadii, IsRenderable}, Radii::{Scale, Outset},
// ContouredBorderGeometry::PixelSnappedContouredBorderWithOutsets.
// See upstream/NOTICES. Only elliptical corners are handled here.
use super::LayoutUnit;
use crate::kurbo_css::{CssBox, NonUniformRoundedRectRadii as Radii};
use anyrender::{NonUniformRoundedRect, NonUniformRoundedRectRadii};
use kurbo::{Insets, Rect, Vec2};

fn sums(r: &Radii) -> (f32, f32) {
    let w = (r.top_left.x as f32 + r.top_right.x as f32)
        .max(r.bottom_left.x as f32 + r.bottom_right.x as f32);
    let h = (r.top_left.y as f32 + r.bottom_left.y as f32)
        .max(r.top_right.y as f32 + r.bottom_right.y as f32);
    (w, h)
}

fn renderable(rect: Rect, radii: &Radii) -> bool {
    let (w, h) = sums(radii);
    w <= rect.width() as f32 * 1.0001 && h <= rect.height() as f32 * 1.0001
}

pub(crate) fn constrain(rect: Rect, r: &mut Radii) {
    let (w, h) = sums(r);
    let mut factor = 1.0f32;
    if w > rect.width() as f32 {
        factor = factor.min(rect.width() as f32 / w);
    }
    if h > rect.height() as f32 {
        factor = factor.min(rect.height() as f32 / h);
    }
    if factor < 1. {
        for corner in [
            &mut r.top_left,
            &mut r.top_right,
            &mut r.bottom_left,
            &mut r.bottom_right,
        ] {
            let x = corner.x as f32 * factor;
            let y = corner.y as f32 * factor;
            *corner = if x > 0. && y > 0. {
                Vec2::new(x.into(), y.into())
            } else {
                Vec2::ZERO
            };
        }
    }
}

pub(super) fn outset(r: &mut Radii, edges: Insets) {
    let shift = |v: f64, delta: f64| {
        if v > 0. {
            (v as f32 + delta as f32).max(0.) as f64
        } else {
            0.
        }
    };
    for (corner, dx, dy) in [
        (&mut r.top_left, edges.x0, edges.y0),
        (&mut r.top_right, edges.x1, edges.y0),
        (&mut r.bottom_left, edges.x0, edges.y1),
        (&mut r.bottom_right, edges.x1, edges.y1),
    ] {
        corner.x = shift(corner.x, dx);
        corner.y = shift(corner.y, dy);
    }
}

fn snap_axis(origin: f64, length: f64) -> (f64, f64) {
    let start = LayoutUnit::from_float(origin as f32);
    let len = LayoutUnit::from_float(length.max(0.) as f32);
    let rounded = f64::from(start.round());
    (
        rounded,
        rounded + f64::from(len.snap_size_allowing_zero(start)),
    )
}

// A replaced image's foreground is clipped after the border and background
// have been painted. Insets include padding as well as the entire border.
pub(crate) fn image_content_clip(frame: &CssBox) -> NonUniformRoundedRect {
    let content = frame.content_box();
    let (x0, x1) = snap_axis(content.x0, content.width());
    let (y0, y1) = snap_axis(content.y0, content.height());
    let rect = Rect::new(x0, y0, x1, y1);
    if !frame.has_border_radius() {
        return rect.into();
    }
    let mut radii = frame.border_radii;
    let b = frame.border_width;
    let p = frame.padding_width;
    outset(
        &mut radii,
        Insets::new(-b.x0 - p.x0, -b.y0 - p.y0, -b.x1 - p.x1, -b.y1 - p.y1),
    );
    // An inset can leave one very large corner. The path backend requires
    // non-overlapping radii even for these non-renderable inner rectangles.
    if !renderable(rect, &radii) {
        constrain(rect, &mut radii);
    }
    NonUniformRoundedRect::new(
        rect,
        NonUniformRoundedRectRadii {
            top_left: radii.top_left,
            top_right: radii.top_right,
            bottom_right: radii.bottom_right,
            bottom_left: radii.bottom_left,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Input order from float_rounded_rect_test.cc is TL, TR, BL, BR.
    fn radii(c: [(f64, f64); 4]) -> Radii {
        let [top_left, top_right, bottom_left, bottom_right] = c.map(Vec2::from);
        Radii {
            top_left,
            top_right,
            bottom_left,
            bottom_right,
        }
    }

    #[test]
    fn chromium_constrain_radii() {
        let rect = Rect::new(-100., -100., 100., 100.);
        let mut empty = Radii::default();
        constrain(Rect::ZERO, &mut empty);
        assert_eq!(empty, Radii::default());
        for (before, after) in [(0., 0.), (10., 10.), (100., 100.), (160., 100.)] {
            let mut r = radii([(before, before); 4]);
            constrain(rect, &mut r);
            assert_eq!(r, radii([(after, after); 4]));
        }
        for (before, after) in [
            (
                [(10., 20.), (100., 250.), (200., 60.), (50., 150.)],
                [(5., 10.), (50., 125.), (100., 30.), (25., 75.)],
            ),
            (
                [(10., 20.), (60., 200.), (250., 100.), (150., 50.)],
                [(5., 10.), (30., 100.), (125., 50.), (75., 25.)],
            ),
        ] {
            let mut r = radii(before);
            constrain(rect, &mut r);
            assert_eq!(r, radii(after));
        }
        let large = Rect::new(0., 0., 85089., 21377.);
        let mut r = radii([
            (1388.89, 1388.89),
            (58711.2, 14750.3),
            (0., 13467.7),
            (85088.6, 21377.3),
        ]);
        constrain(large, &mut r);
        assert!(renderable(large, &r));
        assert_eq!(r.bottom_left, Vec2::ZERO);
    }

    #[test]
    fn chromium_insets_and_outsets_preserve_sharp_corners() {
        let mut r = radii([(5., 10.), (15., 20.), (0., 30.), (35., 0.)]);
        outset(&mut r, Insets::new(10., 40., 30., 20.));
        assert_eq!(r, radii([(15., 50.), (45., 60.), (0., 50.), (65., 0.)]));
        let mut r = radii([(20., 30.), (40., 50.), (0., 60.), (70., 0.)]);
        outset(&mut r, Insets::new(-10., -40., -30., -20.));
        assert_eq!(r, radii([(10., 0.), (10., 10.), (0., 40.), (40., 0.)]));
        let mut r = radii([(5., 0.), (0., 20.), (0., 30.), (35., 0.)]);
        outset(&mut r, Insets::uniform(-10.));
        assert_eq!(r, radii([(0., 0.), (0., 10.), (0., 20.), (25., 0.)]));
        let mut pie = radii([(100., 100.), (0., 0.), (0., 0.), (0., 0.)]);
        let original = pie;
        outset(&mut pie, Insets::uniform(-20.));
        assert!(!renderable(Rect::new(20., 20., 80., 80.), &pie));
        outset(&mut pie, Insets::uniform(20.));
        assert_eq!(pie, original);
    }

    #[test]
    fn inner_border_can_snap_to_zero() {
        assert_eq!(snap_axis(3.125, 0.125), (3., 3.));
        assert_eq!(snap_axis(3.25, 0.25), (3., 4.));
        assert_eq!(snap_axis(4.5, -1.), (5., 5.));
    }
}
