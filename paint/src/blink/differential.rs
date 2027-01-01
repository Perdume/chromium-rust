// Native-endian records generated locally by upstream/compare-geometry.sh.
use super::{
    LayoutUnit,
    replaced::fit_ratio,
    rounded::{constrain, outset},
};
use crate::kurbo_css::NonUniformRoundedRectRadii as Radii;
use kurbo::{Insets, Rect, Vec2};
use taffy::Size;

#[test]
#[ignore = "requires the verified C++ sources via upstream/compare-geometry.sh"]
fn compare_geometry() {
    let input = std::fs::read(std::env::var_os("BLINK_GEOMETRY_VECTORS").unwrap()).unwrap();
    const RECORD_SIZE: usize = 38 * 4;
    assert_eq!(input.len(), 100_000 * RECORD_SIZE);
    for (index, row) in input.as_chunks::<RECORD_SIZE>().0.iter().enumerate() {
        let word = |n: usize| <[u8; 4]>::try_from(&row[n * 4..n * 4 + 4]).unwrap();
        let px = |n| f64::from(f32::from_ne_bytes(word(n)));
        let point = |n| Vec2::new(px(n), px(n + 1));
        let radii = |n| Radii {
            top_left: point(n),
            top_right: point(n + 2),
            bottom_left: point(n + 4),
            bottom_right: point(n + 6),
        };
        let unit = |n| LayoutUnit::from_raw(i32::from_ne_bytes(word(n)));
        let size = |n| Size {
            width: unit(n),
            height: unit(n + 1),
        };
        let mut actual = radii(2);
        constrain(Rect::new(0., 0., px(0), px(1)), &mut actual);
        assert_eq!(actual, radii(10), "ConstrainRadii at {index}");
        outset(&mut actual, Insets::new(px(18), px(19), px(20), px(21)));
        assert_eq!(actual, radii(22), "Outset at {index}");
        assert_eq!(
            fit_ratio(size(30), size(32), false),
            size(34),
            "shrink at {index}"
        );
        assert_eq!(
            fit_ratio(size(30), size(32), true),
            size(36),
            "grow at {index}"
        );
    }
    println!("100,000 matching records for corner constraints, outsets and both aspect ratio fits");
}
