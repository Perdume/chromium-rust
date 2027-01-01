// Blink PhysicalSize, LayoutImageResource::GetNaturalDimensions and
// LayoutReplaced::ComputeObjectFitAndPositionRect. See upstream/NOTICES.
use super::LayoutUnit as Unit;
use style::properties::generated::longhands::object_fit::computed_value::T as Fit;
use taffy::Size;

type Physical = Size<Unit>;

fn nonempty(size: Physical) -> bool {
    size.width > Unit::default() && size.height > Unit::default()
}

// LayoutRatioFromSizeF. Approximate an unrepresentable ratio with bounded
// continued fractions. Numerator and denominator are raw fixed-point values.
fn layout_ratio(ratio: Size<f32>) -> Physical {
    let fixed = ratio.map(Unit::from_float);
    if fixed.map(Unit::as_float) == ratio || ratio.width <= 0. || ratio.height <= 0. {
        return fixed;
    }
    if ratio.width == ratio.height {
        return Size {
            width: Unit::from_pixels(1),
            height: Unit::from_pixels(1),
        };
    }
    let initial = ratio.width / ratio.height;
    let mut x = initial;
    let (mut h0, mut h1, mut k0, mut k1) = (0i32, 1i32, 1i32, 0i32);
    for _ in 0..16 {
        if !x.is_finite() || (initial - h1 as f32 / k1 as f32).abs() < 0.000001 {
            break;
        }
        let a = x.floor() as i32;
        let h = h1.saturating_mul(a).saturating_add(h0);
        let k = k1.saturating_mul(a).saturating_add(k0);
        if h == i32::MAX || k == i32::MAX {
            break;
        }
        (h0, h1, k0, k1) = (h1, h, k1, k);
        x = (x - a as f32).recip();
    }
    if h1 == 0 || k1 == 0 {
        fixed
    } else {
        Size {
            width: Unit::from_raw(h1),
            height: Unit::from_raw(k1),
        }
    }
}

pub(super) fn fit_ratio(bounds: Physical, ratio: Physical, grow: bool) -> Physical {
    if !nonempty(ratio) {
        return bounds;
    }
    let height = bounds.width.mul_div(ratio.height, ratio.width);
    if (grow && height < bounds.height) || (!grow && height > bounds.height) {
        Physical {
            width: bounds.height.mul_div(ratio.width, ratio.height),
            ..bounds
        }
    } else {
        Physical { height, ..bounds }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Natural {
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub ratio: Size<f32>,
}

impl Natural {
    pub fn fixed(size: Size<f32>) -> Self {
        Self {
            width: Some(size.width),
            height: Some(size.height),
            ratio: size,
        }
    }

    pub fn object_size(
        self,
        container: Size<f32>,
        fit: Fit,
        scale: f32,
        density: f32,
    ) -> Size<f32> {
        if fit == Fit::Fill {
            return container;
        }
        let bounds = container.map(Unit::from_float);
        let ratio = layout_ratio(self.ratio);
        let inverse = density.recip();
        let dimension = |value: f32| {
            let zoomed = if scale != 1. && value > 0. {
                (value * scale).max(1.)
            } else {
                value
            };
            Unit::from_float_round(zoomed * inverse)
        };
        let width = self.width.map(dimension);
        let height = self.height.map(dimension);
        let intrinsic = Physical {
            width: width.unwrap_or_default(),
            height: height.unwrap_or_default(),
        };
        if !nonempty(intrinsic) && !nonempty(ratio) {
            return container;
        }
        let fitted = fit_ratio(bounds, ratio, fit == Fit::Cover);
        let scaled = if fit == Fit::ScaleDown {
            // Scale-down caps the result at the underlying source dimensions.
            intrinsic.map(|v| v.scale(inverse.recip()))
        } else {
            intrinsic
        };
        let result = match fit {
            Fit::Fill => bounds,
            Fit::Cover | Fit::Contain => fitted,
            Fit::ScaleDown if fitted.width <= scaled.width => fitted,
            Fit::ScaleDown | Fit::None if nonempty(intrinsic) => scaled,
            Fit::ScaleDown | Fit::None => match (width, height) {
                (Some(w), None) if nonempty(ratio) => Physical {
                    width: w,
                    height: w.mul_div(ratio.height, ratio.width),
                },
                (None, Some(h)) if nonempty(ratio) => Physical {
                    height: h,
                    width: h.mul_div(ratio.width, ratio.height),
                },
                (None, None) => fitted,
                _ => Physical {
                    width: width.unwrap_or(bounds.width),
                    height: height.unwrap_or(bounds.height),
                },
            },
        };
        result.map(Unit::as_float)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn size(width: f32, height: f32) -> Size<f32> {
        Size { width, height }
    }
    #[test]
    fn chromium_fit_to_aspect_ratio() {
        let ratio = layout_ratio(size(50000., 40000.));
        for (bounds, shrink, grow) in [
            (size(2000., 1000.), size(1250., 1000.), size(2000., 1600.)),
            (size(1000., 2000.), size(1000., 800.), size(2500., 2000.)),
        ] {
            let bounds = bounds.map(Unit::from_float);
            assert_eq!(fit_ratio(bounds, ratio, false).map(Unit::as_float), shrink);
            assert_eq!(fit_ratio(bounds, ratio, true).map(Unit::as_float), grow);
        }
        let ratio = layout_ratio(size(1140., 696.));
        let width = Unit::from_pixels(350);
        let reference = Physical {
            width,
            height: width.mul_div(ratio.height, ratio.width),
        };
        assert_eq!(fit_ratio(reference, ratio, false), reference);
        assert_eq!(fit_ratio(reference, ratio, true), reference);
    }
    #[test]
    fn fractional_ratios_and_density() {
        let ratio = layout_ratio(size(0.003, 0.002));
        assert_eq!(ratio.width, Unit::from_raw(3));
        assert_eq!(ratio.height, Unit::from_raw(2));
        let bounds = size(150., 150.);
        let src = Natural::fixed(size(120., 60.));
        assert_eq!(src.object_size(bounds, Fit::None, 1., 2.), size(60., 30.));
        assert_eq!(
            src.object_size(bounds, Fit::ScaleDown, 1., 2.),
            size(120., 60.)
        );
        assert_eq!(src.object_size(bounds, Fit::None, 2., 1.), size(240., 120.));
        assert_eq!(
            src.object_size(bounds, Fit::Contain, 1., 1.),
            size(150., 75.)
        );
        assert_eq!(
            src.object_size(bounds, Fit::Cover, 1., 1.),
            size(300., 150.)
        );
    }
}
