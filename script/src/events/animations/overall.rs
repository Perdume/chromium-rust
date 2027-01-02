// Blink Animation::overallProgress for numeric document timelines.
// An unresolved current time and an infinite end time are distinct.
pub(super) fn progress(attached: bool, current: Option<f64>, end: Option<f64>) -> Option<f64> {
    let time = current.filter(|_| attached)?;
    Some(match end {
        Some(0.) if time >= 0. => 1.,
        Some(0.) | None => 0.,
        Some(end) => (time / end).clamp(0., 1.),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "run upstream/compare-overall.sh with pinned Blink sources"]
    fn blink_overall_progress() {
        let input =
            std::fs::read_to_string(std::env::var("BLINK_OVERALL_VECTORS").unwrap()).unwrap();
        let mut count = 0;
        for line in input.lines() {
            let values = line
                .split_whitespace()
                .map(|v| v.parse::<f64>().unwrap())
                .collect::<Vec<_>>();
            let [attached, time, end, expected] = values[..] else {
                panic!("{line}")
            };
            let value = progress(
                attached != 0.,
                time.is_finite().then_some(time),
                end.is_finite().then_some(end),
            );
            assert_eq!(value, (expected >= 0.).then_some(expected), "{line}");
            count += 1;
        }
        assert_eq!(count, 210);
    }
}
