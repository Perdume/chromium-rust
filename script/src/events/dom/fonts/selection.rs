// Blink FontSelectionValue, FontSelectionAlgorithm and FontFaceCache.
// See upstream/NOTICES for the original copyright and license.
use super::Request;

// Two fractional bits. CSS widths are nonnegative, slopes are limited
// to ±90 degrees and weights to 1..1000, so each distance fits in i16.
pub(in crate::events::dom) fn fixed(value: f32) -> i16 {
    (value * 4.) as i16
}
pub(in crate::events::dom) const ITALIC: i16 = 14 * 4;
type Range = [i16; 2];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Capabilities {
    pub width: Range,
    pub slope: Range,
    pub weight: Range,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            width: [100 * 4; 2],
            slope: [0; 2],
            weight: [400 * 4; 2],
        }
    }
}

impl Capabilities {
    // FontFaceCache expands a default-constructed FontSelectionCapabilities,
    // which starts with [0,0] for each axis, even for strictly positive axes.
    pub const INITIAL_BOUNDS: Self = Self {
        width: [0; 2],
        slope: [0; 2],
        weight: [0; 2],
    };

    pub fn expand(self, other: Self) -> Self {
        let union = |a: Range, b: Range| [a[0].min(b[0]), a[1].max(b[1])];
        Self {
            width: union(self.width, other.width),
            slope: union(self.slope, other.slope),
            weight: union(self.weight, other.weight),
        }
    }

    // IsBetterMatchForRequest compares these in lexicographic order.
    pub fn distances(self, request: &Request, bounds: Self) -> [i16; 3] {
        [
            directional(
                request.width,
                self.width,
                bounds.width,
                request.width > 100 * 4,
            ),
            style(request.slope, self.slope, bounds.slope),
            weight(request.weight, self.weight, bounds.weight),
        ]
    }
}

// StretchDistance and the outer branches of StyleDistance/WeightDistance.
// Search in the preferred direction first, then from the opposite edge
// of the family's available values.
fn directional(q: i16, [a, b]: Range, [lo, hi]: Range, higher: bool) -> i16 {
    if q < a {
        a - if higher { q } else { lo.min(q) }
    } else if q > b {
        (if higher { hi.max(q) } else { q }) - b
    } else {
        0
    }
}

fn style(q: i16, range: Range, bounds: Range) -> i16 {
    let [a, b] = range;
    if q >= ITALIC || q <= -ITALIC {
        return directional(q, range, bounds, q > 0);
    }
    if (a..=b).contains(&q) {
        0
    } else if q >= 0 {
        if b >= 0 && b < q {
            q - b
        } else if a > q {
            a
        } else {
            bounds[1].max(q) - b
        }
    } else if a > q && a <= 0 {
        a - q
    } else if b < q {
        -b
    } else {
        a - bounds[0].min(q)
    }
}

fn weight(q: i16, range: Range, bounds: Range) -> i16 {
    const LOWER: i16 = 400 * 4;
    const UPPER: i16 = 500 * 4;
    let [a, b] = range;
    if !(LOWER..=UPPER).contains(&q) {
        directional(q, range, bounds, q > UPPER)
    } else if (a..=b).contains(&q) {
        0
    } else if a > q && a <= UPPER {
        a - q
    } else if b < q {
        UPPER - b
    } else {
        a - bounds[0].min(q)
    }
}

#[test]
#[ignore = "requires upstream/compare-fonts.sh"]
fn blink_vectors() {
    let data = std::fs::read(std::env::var("BLINK_FONT_VECTORS").unwrap()).unwrap();
    assert_eq!(data.len(), 100000 * (12 + 44));
    let (weights, pairs) = data.split_at(100000 * 12);
    for row in weights.as_chunks::<12>().0 {
        let [q, a, b, lo, hi, result] =
            std::array::from_fn(|i| i16::from_ne_bytes([row[2 * i], row[2 * i + 1]]));
        assert_eq!(weight(q, [a, b], [lo, hi]), result);
    }
    for (index, row) in pairs.as_chunks::<44>().0.iter().enumerate() {
        let values: [i16; 22] =
            std::array::from_fn(|i| i16::from_ne_bytes([row[2 * i], row[2 * i + 1]]));
        let q = Request {
            names: vec![],
            width: values[0],
            slope: values[1],
            weight: values[2],
        };
        let face = |i: usize| Capabilities {
            width: [values[i], values[i + 1]],
            slope: [values[i + 2], values[i + 3]],
            weight: [values[i + 4], values[i + 5]],
        };
        let (a, b) = (face(3), face(12));
        let bounds = Capabilities::INITIAL_BOUNDS.expand(a).expand(b);
        let (x, y) = (a.distances(&q, bounds), b.distances(&q, bounds));
        assert_eq!(x, values[9..12], "case {index} {values:?}");
        assert_eq!(y, values[18..21], "case {index} {values:?}");
        assert_eq!(x < y, values[21] != 0, "case {index} {values:?}");
    }
    eprintln!(
        "Matched Blink on 100000 weight distances and 100000 pairs of three-axis font candidates"
    );
}
