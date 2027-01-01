// Conversion and scaling subset of Blink platform/geometry/layout_unit.h.
// See upstream/NOTICES. Blink's LayoutUnit uses a signed 26.6 fixed point
// value. Conversion from f32 truncates and saturates before ToInt().
#[derive(Clone, Copy)]
pub(super) struct LayoutUnit(i32);

impl LayoutUnit {
    const DENOMINATOR: i32 = 64;

    pub fn from_float_floor(value: f32) -> Self {
        Self((value * Self::DENOMINATOR as f32).floor() as i32)
    }
    pub fn round(self) -> i32 {
        self.to_int()
            + (self.0 % Self::DENOMINATOR + Self::DENOMINATOR / 2).div_euclid(Self::DENOMINATOR)
    }
    pub fn from_pixels(value: u32) -> Self {
        Self(value.min((i32::MAX / Self::DENOMINATOR) as u32) as i32 * Self::DENOMINATOR)
    }
    pub fn scale(self, factor: f32) -> Self {
        let px = self.0 as f32 / Self::DENOMINATOR as f32;
        Self((px * factor * Self::DENOMINATOR as f32) as i32)
    }
    pub fn to_int(self) -> i32 {
        self.0 / Self::DENOMINATOR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn density_correction_uses_f32_then_truncates() {
        assert_eq!(LayoutUnit::from_float_floor(22.5).round(), 23);
        assert_eq!(LayoutUnit::from_float_floor(22.499).round(), 22);
        assert_eq!(LayoutUnit::from_float_floor(-22.5).round(), -22);
        let width = LayoutUnit::from_pixels(64);
        let density = 320.0f32 / 300.;
        assert_eq!(width.scale(density.recip()).to_int(), 59);
        assert_eq!(width.scale(0.5).to_int(), 32);
        assert_eq!(width.scale(f32::INFINITY).to_int(), 33554431);
        assert_eq!(width.scale(f32::NAN).to_int(), 0);
        assert_eq!(width.scale(-0.03).to_int(), -1);
    }
}
