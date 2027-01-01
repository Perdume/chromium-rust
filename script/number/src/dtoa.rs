// Copyright 2011 the V8 project authors. See upstream/V8-LICENSE.
// Ports of base/numbers/{bignum-dtoa,fixed-dtoa}.cc and the number
// string views in src/numbers/conversions.cc. All inputs are binary64.
use num_bigint::BigUint;
use std::cmp::Ordering;

const HIDDEN: u64 = 1 << 52;

struct Binary {
    significand: u64,
    exponent: i32,
}

impl Binary {
    fn new(x: f64) -> Self {
        debug_assert!(x >= 0. && x.is_finite());
        let bits = x.to_bits();
        let field = (bits >> 52) as i32;
        Self {
            significand: (bits & (HIDDEN - 1)) | if field == 0 { 0 } else { HIDDEN },
            exponent: field.max(1) - 1075,
        }
    }

    // FastFixedDtoa: combine the repeated multiplies by five and binary
    // shifts of FillFractionals into one exact u128 for up to 20 places.
    fn fixed(&self, places: u32) -> String {
        let mut digits = if places <= 20 && self.exponent <= 20 {
            if self.exponent >= 0 {
                let mut integer = (u128::from(self.significand) << self.exponent).to_string();
                integer.extend(std::iter::repeat_n('0', places as usize));
                integer
            } else {
                // At most 53 + ceil(log2(5^20)) bits before shifting.
                let product = u128::from(self.significand) * 5u128.pow(places);
                let shift = self.exponent + places as i32;
                let scaled = match shift {
                    0.. => product << shift,
                    ..=-128 => 0,
                    _ => (product + (1 << (-shift - 1))) >> -shift,
                };
                scaled.to_string()
            }
        } else {
            // BignumToFixed: round at exactly 10^-places, including when
            // every significant digit lies beyond the requested precision.
            let n = BigUint::from(self.significand) * BigUint::from(5u8).pow(places);
            let shift = self.exponent + places as i32;
            let scaled = if shift >= 0 {
                n << shift
            } else {
                (n + (BigUint::from(1u8) << (-shift - 1))) >> -shift
            };
            scaled.to_str_radix(10)
        };
        let places = places as usize;
        if places > 0 {
            if digits.len() <= places {
                digits.insert_str(0, &"0".repeat(places + 1 - digits.len()));
            }
            digits.insert(digits.len() - places, '.');
        }
        digits
    }

    // BignumDtoa. None requests the shortest decimal in the input's
    // rounding interval. Some(p) requests exactly p significant digits.
    fn decimal(&self, precision: Option<u32>) -> Digits {
        if self.significand == 0 {
            return Digits {
                text: "0".repeat(precision.unwrap_or(1) as usize),
                point: 1,
            };
        }
        let normalized = self.exponent + 63 - self.significand.leading_zeros() as i32;
        let power = (f64::from(normalized) * std::f64::consts::LOG10_2 - 1e-10).ceil() as i32;
        let ten = BigUint::from(10u8);
        let unit = ten.pow((-power).max(0) as u32) << self.exponent.max(0);
        let mut n = &unit * self.significand;
        let mut d = ten.pow(power.max(0) as u32) << (-self.exponent).max(0);
        let mut lower = BigUint::default();
        let mut upper = BigUint::default();
        let even = self.significand & 1 == 0;
        if precision.is_none() {
            n <<= 1u32;
            d <<= 1u32;
            lower = unit.clone();
            upper = unit;
            // Except at the smallest normal, the predecessor of a power
            // of two is half as far away as its successor.
            if self.significand == HIDDEN && self.exponent != -1074 {
                n <<= 1u32;
                d <<= 1u32;
                upper <<= 1u32;
            }
        }

        // FixupMultiply10. An exact boundary belongs to the even float.
        let inside = |order: Ordering| order.is_gt() || (even && order.is_eq());
        let mut point = power + 1;
        if !inside((&n + &upper).cmp(&d)) {
            point -= 1;
            n *= 10u32;
            lower *= 10u32;
            upper *= 10u32;
        }
        if let Some(count) = precision {
            // GenerateCountedDigits rounds exact halves up in magnitude.
            n *= ten.pow(count - 1);
            let rounded = ((n << 1u32) + &d) / (d << 1u32);
            let mut text = rounded.to_str_radix(10);
            if text.len() > count as usize {
                point += 1;
                text.pop();
            }
            return Digits { text, point };
        }

        // GenerateShortestDigits: stop as soon as rounding either way can
        // recover the input. If both are possible choose nearest, ties even.
        let mut text = String::with_capacity(17);
        loop {
            let mut digit = 0;
            while n >= d {
                n -= &d;
                digit += 1;
            }
            let low = inside(lower.cmp(&n));
            let high = inside((&n + &upper).cmp(&d));
            if high || low {
                let distance = (&n << 1u32).cmp(&d);
                if high && (!low || distance.is_gt() || (distance.is_eq() && digit & 1 == 1)) {
                    digit += 1;
                }
                debug_assert!(digit <= 9);
                text.push(char::from(b'0' + digit));
                return Digits { text, point };
            }
            text.push(char::from(b'0' + digit));
            n *= 10u32;
            lower *= 10u32;
            upper *= 10u32;
        }
    }
}

struct Digits {
    text: String,
    point: i32,
}

impl Digits {
    fn exponential(mut self) -> String {
        if self.text.len() > 1 {
            self.text.insert(1, '.');
        }
        format!("{}e{:+}", self.text, self.point - 1)
    }

    fn standard(mut self, limit: i32) -> String {
        if !(-6..limit).contains(&(self.point - 1)) {
            return self.exponential();
        }
        if self.point <= 0 {
            return format!("0.{}{}", "0".repeat((-self.point) as usize), self.text);
        }
        let point = self.point as usize;
        if point < self.text.len() {
            self.text.insert(point, '.');
        } else {
            self.text
                .extend(std::iter::repeat_n('0', point - self.text.len()));
        }
        self.text
    }
}

// DoubleToRadixStringView, with separate digit vectors instead of a buffer
// filled from the middle. Like normal JS execution, retain subnormals.
fn radix_string(value: f64, radix: u32) -> String {
    let base = f64::from(radix);
    let mut integer = value.floor();
    let mut fraction = value - integer;
    let mut delta = ((value.next_up() - value) * 0.5).max(f64::from_bits(1));
    let mut right = Vec::new();
    while fraction >= delta {
        fraction *= base;
        delta *= base;
        let digit = fraction as u32;
        right.push(digit);
        fraction -= f64::from(digit);
        if (fraction > 0.5 || (fraction == 0.5 && digit & 1 == 1)) && fraction + delta > 1.0 {
            loop {
                let Some(last) = right.pop() else {
                    integer += 1.0;
                    break;
                };
                if last + 1 < radix {
                    right.push(last + 1);
                    break;
                }
            }
            break;
        }
    }
    let mut left = Vec::new();
    // Binary64 cannot represent the low digits beyond its 53-bit precision.
    while integer / base >= (1u64 << 53) as f64 {
        integer /= base;
        left.push('0');
    }
    loop {
        let remainder = integer % base;
        left.push(char::from_digit(remainder as u32, radix).unwrap());
        integer = (integer - remainder) / base;
        if integer == 0.0 {
            break;
        }
    }
    let mut result: String = left.into_iter().rev().collect();
    if !right.is_empty() {
        result.push('.');
        result.extend(
            right
                .into_iter()
                .map(|n| char::from_digit(n, radix).unwrap()),
        );
    }
    result
}

#[derive(Clone, Copy, Debug)]
pub enum Format {
    Radix(u32),
    Fixed(u32),
    Precision(u32),
    Exponential(Option<u32>),
}

/// Format a JS Number after the caller has performed ToIntegerOrInfinity.
///
/// # Panics
/// Panics for a radix outside 2..=36, a precision outside 1..=100,
/// or a fractional digit count above 100.
pub fn render(x: f64, format: Format) -> String {
    match format {
        Format::Radix(base) => assert!((2..=36).contains(&base)),
        Format::Fixed(f) | Format::Exponential(Some(f)) => assert!(f <= 100),
        Format::Precision(p) => assert!((1..=100).contains(&p)),
        Format::Exponential(None) => {}
    }
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x < 0. { "-Infinity" } else { "Infinity" }.into();
    }
    // IntToStringView shortcut. Both zero signs serialize as "0".
    if matches!(format, Format::Radix(10)) && x == f64::from(x as i32) {
        return (x as i32).to_string();
    }
    let value = x.abs();
    let binary = Binary::new(value);
    let mut result = match format {
        Format::Fixed(f) if value < 1e21 => binary.fixed(f),
        Format::Radix(10) | Format::Fixed(_) => binary.decimal(None).standard(21),
        Format::Radix(base) => radix_string(value, base),
        Format::Precision(p) => binary.decimal(Some(p)).standard(p as i32),
        Format::Exponential(f) => binary.decimal(f.map(|x| x + 1)).exponential(),
    };
    // Negative zero itself loses its sign, a negative rounded to zero keeps it.
    if x < 0. {
        result.insert(0, '-');
    }
    result
}
