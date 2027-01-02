// Blink AnimationClock::UpdateTime and CurrentTime. Store unrounded internal
// microseconds. Apply document time clamping only at the JS boundary.
#[derive(Default)]
pub(super) struct AnimationClock {
    time_us: u64,
    sampled: bool,
}

impl AnimationClock {
    pub fn task_start(&mut self) {
        self.sampled = false;
    }
    pub fn update(&mut self, frame_us: u64) -> u64 {
        self.sampled = true;
        self.time_us = self.time_us.max(frame_us);
        self.time_us
    }
    pub fn current(&mut self, now: u64, dynamic: bool) -> u64 {
        if dynamic && !self.sampled {
            let elapsed = now.saturating_sub(self.time_us);
            self.update(now.saturating_sub(elapsed % super::INTERVAL));
        }
        self.time_us
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "run upstream/compare-animation-clock.sh with pinned Blink sources"]
    fn blink_animation_clock() {
        let input =
            std::fs::read_to_string(std::env::var("BLINK_ANIMATION_CLOCK").unwrap()).unwrap();
        let mut count = 0;
        for line in input.lines() {
            let values = line
                .split_whitespace()
                .map(|x| x.parse::<i64>().unwrap())
                .collect::<Vec<_>>();
            let [start, delta, dynamic, next, first, second, later, last] = values[..] else {
                panic!("{line}")
            };
            let mut clock = AnimationClock::default();
            clock.update(start as u64);
            if next != 0 {
                clock.task_start();
            }
            let now = start + delta;
            assert_eq!(
                clock.current(now.max(0) as u64, dynamic != 0),
                first as u64,
                "{line}"
            );
            let now = (now + 50000) as u64;
            assert_eq!(clock.current(now, dynamic != 0), second as u64, "{line}");
            clock.task_start();
            assert_eq!(clock.current(now, true), later as u64, "{line}");
            clock.update(start as u64);
            assert_eq!(clock.current(now, true), last as u64, "{line}");
            count += 1;
        }
        assert_eq!(count, 220);
    }
}
