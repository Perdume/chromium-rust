// Copyright 2018 The Chromium Authors. See upstream/CHROMIUM-LICENSE.
// Port of Blink timing/time_clamper.cc, with a microsecond clock for
// deterministic ordering of virtual frames and timers.
use boa_engine::context::time::{Clock, JsInstant};
use std::cell::Cell;

pub(super) struct VirtualClock {
    elapsed_us: Cell<u64>,
    epoch_ms: i64,
}

impl VirtualClock {
    pub fn new(epoch_ms: i64) -> Self {
        Self {
            elapsed_us: Cell::new(0),
            epoch_ms,
        }
    }

    pub fn advance_to(&self, deadline: u64) {
        self.elapsed_us.set(deadline.max(self.elapsed_us.get()));
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> JsInstant {
        let us = self.elapsed_us.get();
        JsInstant::new(us / 1_000_000, (us % 1_000_000) as u32 * 1000)
    }

    fn system_time_millis(&self) -> i64 {
        self.epoch_ms + (self.elapsed_us.get() / 1000) as i64
    }
}

pub(super) struct TimeClamper(pub u64);

impl TimeClamper {
    fn threshold(&self, floor: i64, quantum: i64) -> f64 {
        let mut v = floor as u64 ^ self.0;
        v ^= v >> 33;
        v = v.wrapping_mul(0xff51_afd7_ed55_8ccd);
        v ^= v >> 33;
        v = v.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
        v ^= v >> 33;
        let bits = (v & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000;
        floor as f64 + quantum as f64 * (f64::from_bits(bits) - 1.0)
    }

    fn clamp(&self, us: i64, isolated: bool) -> i64 {
        let magnitude = us.saturating_abs();
        let low = magnitude % 10_000_000_000;
        let quantum = if isolated { 5 } else { 100 };
        let floor = low - low % quantum;
        let rounded = if low as f64 >= self.threshold(floor, quantum) {
            floor + quantum
        } else {
            floor
        };
        let result = (magnitude - low).saturating_add(rounded);
        if us < 0 { -result } else { result }
    }

    pub fn milliseconds(&self, us: u64) -> f64 {
        // No document in this browser currently has cross-origin isolation.
        self.clamp(us as i64, false) as f64 / 1000.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_steps_determinism_sign_and_overflow() {
        for (isolated, step) in [(true, 5), (false, 100)] {
            let a = TimeClamper(131);
            let b = TimeClamper(2027);
            let mut prev = 0;
            let mut different = false;
            for us in 0..step * 100 {
                let t = a.clamp(us, isolated);
                assert_eq!(t, a.clamp(us, isolated));
                assert_eq!(-t, a.clamp(-us, isolated));
                assert!(t == prev || t == prev + step);
                different |= t != b.clamp(us, isolated);
                prev = t;
            }
            assert!(different);
            for seed in 0..10000 {
                let c = TimeClamper(seed);
                assert!(c.clamp(i64::MIN, isolated) < 0);
                assert_eq!(-c.clamp(i64::MIN, isolated), c.clamp(i64::MAX, isolated));
            }
        }
    }

    #[test]
    #[ignore = "run upstream/compare-time.sh with verified Blink sources"]
    fn compare_time_clamper() {
        let path = std::env::var("BLINK_TIME_VECTORS").unwrap();
        let vectors = std::fs::read(path).unwrap();
        assert_eq!(vectors.len(), 100_000 * 32);
        for (i, row) in vectors.as_chunks::<32>().0.iter().enumerate() {
            let field = |n: usize| i64::from_le_bytes(row[n..n + 8].try_into().unwrap());
            let clamper = TimeClamper(field(0) as u64);
            assert_eq!(clamper.clamp(field(8), false), field(16), "coarse {i}");
            assert_eq!(clamper.clamp(field(8), true), field(24), "fine {i}");
        }
        println!("200,000 matching time values at 100us and 5us resolution");
    }
}
