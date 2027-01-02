// Blink timing_calculations.cc: CalculateOverallProgress,
// CalculateSimpleIterationProgress, CalculateCurrentIteration,
// IsCurrentDirectionForwards and CalculateDirectedProgress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
    Active,
    After,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

fn same_time(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 0.001
}
fn near_zero(x: f64) -> bool {
    x.abs() <= 2. * f64::EPSILON
}

/// Return the current iteration and directed progress before easing.
/// Arguments use milliseconds. Missing active time means the effect is out of fill.
pub fn iteration(
    phase: Phase,
    active: Option<f64>,
    duration: f64,
    count: f64,
    start: f64,
    direction: Direction,
) -> Option<(f64, f64)> {
    let time = active?;
    let total = if duration == 0. || count == 0. {
        0.
    } else {
        duration * count
    };
    let overall = start
        + if same_time(duration, 0.) {
            if phase == Phase::Before { 0. } else { count }
        } else {
            time / duration
        };
    let mut fraction = if overall.is_infinite() {
        start.fract()
    } else {
        overall.fract()
    };
    if near_zero(fraction) && phase != Phase::Before && same_time(time, total) && !near_zero(count)
    {
        fraction = 1.;
    }
    let index = if phase == Phase::After && count.is_infinite() {
        f64::INFINITY
    } else if fraction == 1. {
        (overall.floor() - 1.).max(0.)
    } else {
        overall.floor()
    };
    let even = index.is_infinite() || near_zero(index % 2.);
    let forward = match direction {
        Direction::Normal => true,
        Direction::Reverse => false,
        Direction::Alternate => even,
        Direction::AlternateReverse => !even,
    };
    Some((index, if forward { fraction } else { 1. - fraction }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run upstream/compare-iteration.sh with pinned Blink sources"]
    fn blink_iteration() {
        let text =
            std::fs::read_to_string(std::env::var("BLINK_ITERATION_VECTORS").unwrap()).unwrap();
        let mut count = 0;
        for line in text.lines() {
            let values = line
                .split_whitespace()
                .map(|v| v.parse::<f64>().unwrap())
                .collect::<Vec<_>>();
            let [
                phase,
                duration,
                n,
                start,
                time,
                dir,
                expected_index,
                expected_progress,
            ] = values[..]
            else {
                panic!("invalid vector")
            };
            let phase = [Phase::Before, Phase::Active, Phase::After][phase as usize];
            let direction = [
                Direction::Normal,
                Direction::Reverse,
                Direction::Alternate,
                Direction::AlternateReverse,
            ][dir as usize];
            let (index, progress) =
                iteration(phase, Some(time), duration, n, start, direction).unwrap();
            assert_eq!(index, expected_index, "{line}");
            assert!(
                (progress - expected_progress).abs() <= 2. * f64::EPSILON,
                "{line}"
            );
            count += 1;
        }
        assert_eq!(count, 2688);
    }
    #[test]
    fn unresolved_and_infinite() {
        assert_eq!(
            iteration(Phase::Before, None, 10., 2., 0., Direction::Normal),
            None
        );
        assert_eq!(
            iteration(
                Phase::After,
                Some(0.),
                0.,
                f64::INFINITY,
                0.25,
                Direction::AlternateReverse
            ),
            Some((f64::INFINITY, 0.75))
        );
    }
}
