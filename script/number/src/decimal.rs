// Copyright 2012 the V8 project authors. See upstream/V8-LICENSE.
// Rust port of the Strtod paths in v8/src/base/numbers/strtod.cc,
// including the operations on DiyFp, Double and the powers-of-ten cache.
use super::powers::CACHED;
use num_bigint::BigUint;

const LIMIT: usize = 780;
const HIDDEN: u64 = 1 << 52;
const POW10: [f64; 23] = [
    1., 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

// Store only the significant part. V8 keeps a final nonzero marker when
// discarding digits so even a very distant digit can break an exact tie.
pub(super) struct Decimal {
    digits: [u8; LIMIT],
    len: usize,
    exponent: i64,
}

impl Decimal {
    pub fn new() -> Self {
        Self {
            digits: [0; LIMIT],
            len: 0,
            exponent: 0,
        }
    }

    pub fn push(&mut self, digit: u8, fractional: bool) {
        self.exponent -= i64::from(fractional);
        if self.len == 0 && digit == 0 {
            return;
        }
        if self.len == LIMIT {
            if digit != 0 {
                self.digits[LIMIT - 1] = 1;
            }
            self.exponent += 1;
            return;
        }
        self.digits[self.len] = digit;
        self.len += 1;
    }

    pub fn value(mut self, exponent: i64) -> f64 {
        if self.len == 0 {
            return 0.;
        }
        self.exponent = self.exponent.saturating_add(exponent);
        let order = self.exponent.saturating_add(self.len as i64);
        if order > 309 {
            return f64::INFINITY;
        }
        if order <= -324 {
            return 0.;
        }
        while self.digits[self.len - 1] == 0 {
            self.len -= 1;
            self.exponent += 1;
        }
        let digits = &self.digits[..self.len];
        let exp = self.exponent as i32;
        if let Some(exact) = double_strtod(digits, exp) {
            return exact;
        }
        let (guess, certain) = diy_strtod(digits, exp);
        if certain || guess.is_infinite() {
            return guess;
        }
        bignum_strtod(digits, exp, guess)
    }
}

fn double_strtod(digits: &[u8], exp: i32) -> Option<f64> {
    if digits.len() > 15 || exp < -22 {
        return None;
    }
    let value = digits.iter().fold(0u64, |n, &d| n * 10 + u64::from(d)) as f64;
    if exp < 0 {
        return Some(value / POW10[(-exp) as usize]);
    }
    let exp = exp as usize;
    if exp < POW10.len() {
        return Some(value * POW10[exp]);
    }
    let extra = 15 - digits.len();
    POW10
        .get(exp - extra)
        .map(|scale| value * POW10[extra] * scale)
}

struct DiyFp {
    f: u64,
    e: i32,
}

impl DiyFp {
    fn normalize(&mut self) -> u32 {
        let shift = self.f.leading_zeros();
        self.f <<= shift;
        self.e -= shift as i32;
        shift
    }
    fn multiply(&mut self, other: Self) {
        let product = u128::from(self.f) * u128::from(other.f);
        self.f = (product >> 64) as u64 + ((product as u64) >> 63);
        self.e += other.e + 64;
    }
    fn into_double(mut self) -> f64 {
        while self.f >= HIDDEN * 2 {
            self.f >>= 1;
            self.e += 1;
        }
        if self.e >= 972 {
            return f64::INFINITY;
        }
        if self.e < -1074 || self.f == 0 {
            return 0.;
        }
        while self.e > -1074 && self.f < HIDDEN {
            self.f <<= 1;
            self.e -= 1;
        }
        let biased = if self.f < HIDDEN {
            0
        } else {
            (self.e + 1075) as u64
        };
        f64::from_bits((biased << 52) | (self.f & (HIDDEN - 1)))
    }
}

// Return either a correctly rounded result or the lower of the two
// candidate doubles. Track the maximum error in eighths of a unit.
fn diy_strtod(digits: &[u8], mut exp: i32) -> (f64, bool) {
    let mut input = DiyFp { f: 0, e: 0 };
    let mut consumed = 0;
    for &d in digits {
        if input.f >= u64::MAX / 10 {
            input.f += u64::from(d >= 5);
            break;
        }
        input.f = input.f * 10 + u64::from(d);
        consumed += 1;
    }
    let rest = digits.len() - consumed;
    exp += rest as i32;
    let mut error = if rest == 0 { 0u64 } else { 4 };
    error <<= input.normalize();
    if exp < -348 {
        return (0., true);
    }
    let (f, e) = CACHED[((exp + 348) / 8) as usize];
    let adjust = (exp + 348) % 8;
    if adjust != 0 {
        let mut power = DiyFp {
            f: 10u64.pow(adjust as u32),
            e: 0,
        };
        power.normalize();
        input.multiply(power);
        if digits.len() + adjust as usize > 19 {
            error += 4;
        }
    }
    input.multiply(DiyFp { f, e });
    error += 8 + u64::from(error != 0);
    error <<= input.normalize();
    let effective = (64 + input.e + 1074).clamp(0, 53);
    let mut drop = 64 - effective;
    if drop >= 61 {
        // Leave enough room for the denominator when near subnormal zero.
        let shift = drop - 60;
        input.f >>= shift;
        input.e += shift;
        error = (error >> shift) + 9;
        drop -= shift;
    }
    let discarded = (input.f & ((1u64 << drop) - 1)) * 8;
    let half = (1u64 << (drop - 1)) * 8;
    let rounded = DiyFp {
        f: (input.f >> drop) + u64::from(discarded >= half + error),
        e: input.e + drop,
    };
    (rounded.into_double(), discarded.abs_diff(half) >= error)
}

// BignumStrtod compares the decimal integer with the exact midpoint above
// the lower candidate. num-bigint supplies the integer primitives.
fn bignum_strtod(digits: &[u8], exp: i32, guess: f64) -> f64 {
    let bits = guess.to_bits();
    let biased = (bits >> 52) as i32;
    let significand = (bits & (HIDDEN - 1)) | if biased == 0 { 0 } else { HIDDEN };
    let boundary_exp = biased.max(1) - 1076;
    let mut input = BigUint::from_radix_be(digits, 10).expect("decimal digits");
    let mut boundary = BigUint::from(2 * significand + 1);
    let scale = BigUint::from(10u32).pow(exp.unsigned_abs());
    if exp >= 0 {
        input *= scale;
    } else {
        boundary *= scale;
    }
    if boundary_exp > 0 {
        boundary <<= boundary_exp as usize;
    } else {
        input <<= (-boundary_exp) as usize;
    }
    if input > boundary || (input == boundary && significand & 1 != 0) {
        guess.next_up()
    } else {
        guess
    }
}
