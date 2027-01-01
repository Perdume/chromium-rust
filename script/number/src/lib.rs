// Copyright 2011 the V8 project authors. See upstream/V8-LICENSE.
// Rust ports of v8/src/numbers/conversions{,-inl}.{cc,h} and the
// StringParseInt / StringParseFloat entry points in runtime-numbers.cc.
mod decimal;
mod dtoa;
mod powers;
use decimal::Decimal;
pub use dtoa::{Format, render};
use std::iter::Peekable;

// ECMAScript WhiteSpace + LineTerminator. U+0085 is not on this list.
pub fn whitespace(c: u16) -> bool {
    matches!(c, 9..=13|32|0xa0|0x1680|0x2000..=0x200a|0x2028|0x2029|0x202f|0x205f|0x3000|0xfeff)
}

fn input(units: impl Iterator<Item = u16>) -> (bool, Peekable<impl Iterator<Item = u8>>) {
    // After leading whitespace, every valid token is ASCII. A lone surrogate
    // or any other non-ASCII unit terminates the prefix.
    let mut text = units
        .skip_while(|&u| whitespace(u))
        .take_while(|&u| u < 128)
        .map(|u| u as u8)
        .peekable();
    let negative = text.next_if_eq(&b'-').is_some();
    if !negative {
        text.next_if_eq(&b'+');
    }
    (negative, text)
}

pub fn double_to_i32(x: f64) -> i32 {
    if (i32::MIN as f64..=i32::MAX as f64).contains(&x) {
        return x as i32;
    }
    let bits = x.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32 - 1075;
    let significand = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    let magnitude = match exponent {
        -52..=-1 => significand >> -exponent,
        0..=31 => significand << exponent,
        _ => return 0,
    } as i32;
    if x.is_sign_negative() {
        magnitude.wrapping_neg()
    } else {
        magnitude
    }
}

pub fn parse_int(units: impl Iterator<Item = u16>, radix: i32) -> f64 {
    if radix != 0 && !(2..=36).contains(&radix) {
        return f64::NAN;
    }
    let (negative, mut s) = input(units);
    let mut base = if radix == 0 { 10 } else { radix as u32 };
    let mut leading_zero = false;
    if matches!(radix, 0 | 16) && s.next_if_eq(&b'0').is_some() {
        if s.next_if(|&c| matches!(c, b'x' | b'X')).is_some() {
            base = 16;
        } else {
            leading_zero = true;
        }
    }
    while s.next_if_eq(&b'0').is_some() {
        leading_zero = true;
    }
    let mut digits = s.map_while(|c| char::from(c).to_digit(base)).peekable();
    let value = if digits.peek().is_none() {
        if leading_zero {
            0.
        } else {
            return f64::NAN;
        }
    } else if base == 10 {
        let mut decimal = Decimal::new();
        // More than 309 significant integer digits always overflow binary64.
        for digit in digits.take(310) {
            decimal.push(digit as u8, false);
        }
        decimal.value(0)
    } else if base.is_power_of_two() {
        power_of_two(digits, base.trailing_zeros())
    } else {
        generic_radix(digits, base)
    };
    if negative { -value } else { value }
}

// InternalStringToIntDouble. Read up to 53 significant bits, then track the
// discarded bits plus whether any subsequent digit breaks an exact tie.
fn power_of_two(mut digits: impl Iterator<Item = u32>, shift: u32) -> f64 {
    let mut number = 0u64;
    while let Some(digit) = digits.next() {
        number = (number << shift) | u64::from(digit);
        if number < 1u64 << 53 {
            continue;
        }
        let dropped = number.ilog2() - 52;
        let low = number & ((1u64 << dropped) - 1);
        number >>= dropped;
        let mut exponent = dropped;
        let mut zero_tail = true;
        for d in digits {
            zero_tail &= d == 0;
            exponent += shift;
            if exponent > 971 {
                return f64::INFINITY;
            }
        }
        let half = 1u64 << (dropped - 1);
        if low > half || (low == half && (!zero_tail || number & 1 != 0)) {
            number += 1;
        }
        // The leading bit and any carry become part of the biased exponent.
        return f64::from_bits(number + (u64::from(exponent + 1074) << 52));
    }
    number as f64
}

// Keep V8's exact grouping for bases where implementations may approximate.
fn generic_radix(digits: impl Iterator<Item = u32>, radix: u32) -> f64 {
    let mut result = 0.;
    let (mut multiplier, mut part) = (1u32, 0u32);
    for digit in digits {
        if multiplier * radix > u32::MAX / 36 {
            result = result * f64::from(multiplier) + f64::from(part);
            multiplier = 1;
            part = 0;
        }
        multiplier *= radix;
        part = part * radix + digit;
    }
    result * f64::from(multiplier) + f64::from(part)
}

// InternalStringToDouble with ALLOW_TRAILING_JUNK. V8 uses fast_float;
// here a bounded decimal scanner feeds the ported Strtod conversion.
pub fn parse_float(units: impl Iterator<Item = u16>) -> f64 {
    let (negative, mut s) = input(units);
    decimal_literal(&mut s, negative, false)
}

// InternalStringToDouble with ALLOW_NON_DECIMAL_PREFIX. Unlike parseFloat,
// the complete input must match. Only unsigned integers may have a prefix.
pub fn string_to_number(units: impl Iterator<Item = u16>) -> f64 {
    let mut units = units.skip_while(|&c| whitespace(c)).peekable();
    let result = {
        let mut s = std::iter::from_fn(|| {
            units
                .next_if(|&c| !whitespace(c))
                .map(|c| u8::try_from(c).unwrap_or(255))
        })
        .peekable();
        if s.peek().is_none() {
            return 0.;
        }
        let zero = s.next_if_eq(&b'0').is_some();
        let shift = if zero {
            match s.peek() {
                Some(b'x' | b'X') => 4,
                Some(b'o' | b'O') => 3,
                Some(b'b' | b'B') => 1,
                _ => 0,
            }
        } else {
            0
        };
        if shift > 0 {
            s.next();
            let mut digits = std::iter::from_fn(|| {
                let digit = char::from(*s.peek()?).to_digit(1 << shift)?;
                s.next();
                Some(digit)
            })
            .peekable();
            if digits.peek().is_none() {
                return f64::NAN;
            }
            let value = power_of_two(&mut digits, shift);
            // Overflow does not excuse junk at the end.
            digits.for_each(drop);
            if s.next().is_some() {
                return f64::NAN;
            }
            value
        } else {
            let mut s = zero.then_some(b'0').into_iter().chain(s).peekable();
            let negative = s.next_if_eq(&b'-').is_some();
            if !negative {
                s.next_if_eq(&b'+');
            }
            let value = decimal_literal(&mut s, negative, true);
            if s.next().is_some() {
                return f64::NAN;
            }
            value
        }
    };
    if units.all(whitespace) {
        result
    } else {
        f64::NAN
    }
}

fn decimal_literal(
    s: &mut Peekable<impl Iterator<Item = u8>>,
    negative: bool,
    strict: bool,
) -> f64 {
    if s.peek() == Some(&b'I') {
        if !s.by_ref().take(8).eq(b"Infinity".iter().copied()) {
            return f64::NAN;
        }
        return if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut number = Decimal::new();
    let mut any = false;
    let mut fraction = false;
    while let Some(&c) = s.peek() {
        match c {
            b'0'..=b'9' => {
                any = true;
                number.push(c - b'0', fraction);
            }
            b'.' if !fraction => fraction = true,
            _ => break,
        }
        s.next();
    }
    if !any {
        return f64::NAN;
    }
    let mut exp = 0i64;
    if s.next_if(|&c| matches!(c, b'e' | b'E')).is_some() {
        let minus = s.next_if_eq(&b'-').is_some();
        if !minus {
            s.next_if_eq(&b'+');
        }
        // An incomplete exponent contributes nothing to the accepted prefix.
        if strict && !s.peek().is_some_and(u8::is_ascii_digit) {
            return f64::NAN;
        }
        while let Some(c) = s.next_if(u8::is_ascii_digit) {
            exp = exp.saturating_mul(10).saturating_add(i64::from(c - b'0'));
        }
        if minus {
            exp = -exp;
        }
    }
    let value = number.value(exp);
    if negative { -value } else { value }
}
