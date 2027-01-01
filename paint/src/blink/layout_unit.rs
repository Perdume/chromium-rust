// Conversion and scaling subset of Blink platform/geometry/layout_unit.h.
// See upstream/NOTICES. Blink's LayoutUnit uses a signed 26.6 fixed point
// value. Conversion from f32 truncates and saturates before ToInt().
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub struct LayoutUnit(i32);

impl LayoutUnit {
    const DENOMINATOR: i32 = 64;

    pub(super) fn from_raw(value: i32) -> Self {
        Self(value)
    }
    pub(super) fn mul_div(self, multiplier: Self, divisor: Self) -> Self {
        let result = i64::from(self.0) * i64::from(multiplier.0) / i64::from(divisor.0);
        Self(result.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
    }
    pub(crate) fn from_float(value: f32) -> Self {
        Self((value * Self::DENOMINATOR as f32) as i32)
    }
    pub(crate) fn as_float(self) -> f32 {
        self.0 as f32 / Self::DENOMINATOR as f32
    }
    pub(crate) fn snap_size_allowing_zero(self, location: Self) -> i32 {
        let fraction = Self(location.0 % Self::DENOMINATOR);
        Self(self.0.saturating_add(fraction.0)).round() - fraction.round()
    }
    pub(super) fn from_float_round(value: f32) -> Self {
        Self((value * Self::DENOMINATOR as f32).round() as i32)
    }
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
        Self::from_float(self.as_float() * factor)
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
