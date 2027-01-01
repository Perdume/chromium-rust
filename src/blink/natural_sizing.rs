// NaturalSizingInfo, ConcreteObjectSizeImpl and ImageLoader's SVG defaults.
// See upstream/NOTICES. Keep the ratio as two floats: Blink multiplies first.
use blitz_dom::node::SvgImageData;
use blitz_paint::blink::LayoutUnit;

fn concrete_size(width: Option<f32>, height: Option<f32>, ratio: Option<(f32, f32)>) -> (f32, f32) {
    let (dw, dh) = (300., 150.);
    let Some((x, y)) = ratio.filter(|&(x, y)| x > 0. && y > 0.) else {
        return (width.unwrap_or(dw), height.unwrap_or(dh));
    };
    match (width, height) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * y / x),
        (None, Some(h)) => (h * x / y, h),
        (None, None) => {
            let w = dh * x / y;
            if w <= dw { (w, dh) } else { (dw, dw * y / x) }
        }
    }
}

pub(super) fn svg_size(svg: &SvgImageData, inverse: f32) -> (u32, u32) {
    let ratio = svg
        .intrinsic_dimensions
        .view_box
        .map(|v| (v.width(), v.height()));
    let (w, h) = concrete_size(
        svg.intrinsic_width().map(|w| w * inverse),
        svg.intrinsic_height().map(|h| h * inverse),
        ratio,
    );
    let round = |dimension| LayoutUnit::from_float_floor(dimension).round().max(0) as u32;
    (round(w), round(h))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn svg_intrinsic_dimensions_and_default_box() {
        let square = Some((1., 1.));
        let wide = Some((4., 1.));
        assert_eq!(concrete_size(None, None, None), (300., 150.));
        assert_eq!(concrete_size(None, None, square), (150., 150.));
        assert_eq!(concrete_size(None, None, wide), (300., 75.));
        assert_eq!(concrete_size(Some(90.), None, None), (90., 150.));
        assert_eq!(concrete_size(None, Some(35.), None), (300., 35.));
        assert_eq!(concrete_size(Some(90.), None, wide), (90., 22.5));
        assert_eq!(concrete_size(None, Some(35.), wide), (140., 35.));
        assert_eq!(concrete_size(Some(90.), Some(35.), wide), (90., 35.));
    }
}
