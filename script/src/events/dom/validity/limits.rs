// Blink StepRange and the numeric conversions in the temporal InputTypes.
// Dates use integral days since the Unix epoch, weeks use ISO Mondays,
// times and local datetimes use milliseconds (never the host time zone).
use super::*;
use time::{Date, Month, Time, Weekday};

fn digits(s: &str, n: usize) -> Option<u8> {
    (s.len() == n && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}
fn year(s: &str) -> Option<i32> {
    if s.len() < 4 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|y| *y > 0)
}
fn month(s: &str) -> Option<(i32, Month)> {
    let (y, m) = s.split_once('-')?;
    Some((year(y)?, Month::try_from(digits(m, 2)?).ok()?))
}
fn days(s: &str) -> Option<i32> {
    let (ym, d) = s.rsplit_once('-')?;
    let (y, m) = month(ym)?;
    Some(
        Date::from_calendar_date(y, m, digits(d, 2)?)
            .ok()?
            .to_julian_day()
            - 2440588,
    )
}
fn clock(s: &str) -> Option<f64> {
    let (h, ms) = s.split_once(':')?;
    let (m, s) = ms.split_once(':').unwrap_or((ms, "00"));
    let (s, sub) = if let Some((s, frac)) = s.split_once('.') {
        if !(1..=3).contains(&frac.len()) || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        (
            s,
            frac.parse::<u16>().ok()? * 10u16.pow(3 - frac.len() as u32),
        )
    } else {
        (s, 0)
    };
    let t = Time::from_hms_milli(digits(h, 2)?, digits(m, 2)?, digits(s, 2)?, sub).ok()?;
    Some((t - Time::MIDNIGHT).whole_milliseconds() as f64)
}
fn number(s: &str) -> Option<f64> {
    let mantissa = s.split(['e', 'E']).next()?;
    if mantissa.starts_with('+') || mantissa.ends_with('.') {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}
pub(super) fn parse(t: &str, s: &str) -> Option<f64> {
    Some(match t {
        "date" => f64::from(days(s)?),
        "month" => {
            let (y, m) = month(s)?;
            f64::from(y - 1970) * 12.0 + f64::from(m as u8) - 1.0
        }
        "week" => {
            let (y, w) = s.split_once("-W")?;
            let d = Date::from_iso_week_date(year(y)?, digits(w, 2)?, Weekday::Monday).ok()?;
            f64::from(d.to_julian_day() - 2440585) / 7.0
        }
        "time" => clock(s)?,
        "datetime-local" => {
            let (date, time) = s.split_once([' ', 'T'])?;
            f64::from(days(date)?) * 86400000.0 + clock(time)?
        }
        "number" => number(s)?,
        _ => return None,
    })
}

#[derive(Default)]
pub(super) struct Limits {
    pub under: bool,
    pub over: bool,
    pub mismatch: bool,
}
impl Limits {
    pub fn valid(&self) -> bool {
        !(self.under || self.over || self.mismatch)
    }
}

pub(super) fn limits(o: &JsObject) -> Limits {
    if !tag(o, "INPUT") {
        return Limits::default();
    }
    let t = control_type(o);
    let t = t.as_str();
    if !matches!(
        t,
        "number" | "date" | "month" | "week" | "time" | "datetime-local"
    ) {
        return Limits::default();
    }
    let Some(v) = parse(t, &value(o).to_std_string_lossy()) else {
        return Limits::default();
    };
    let get = |key| attr(o, key).and_then(|s| parse(t, &s.to_std_string_lossy()));
    let min = get("min");
    let max = get("max");
    let mut under = min.is_some_and(|m| v < m);
    let mut over = max.is_some_and(|m| v > m);
    if t == "time" && min.zip(max).is_some_and(|(a, b)| a > b) {
        under &= over;
        over = under;
    }
    let step = attr(o, "step").unwrap_or_default().to_std_string_lossy();
    let mismatch = if step.eq_ignore_ascii_case("any") {
        false
    } else {
        let base = min.or_else(|| get("value")).unwrap_or_default();
        let step = number(&step).filter(|s| *s > 0.0);
        let step = match t {
            "number" => step.unwrap_or(1.0),
            "datetime-local" | "time" => (1000.0 * step.unwrap_or(60.0)).round().max(1.0),
            _ => step.unwrap_or(1.0).round().max(1.0),
        };
        let distance = (v - base).abs();
        let rem = distance % step;
        let error = if t == "number" {
            step / 16777216.0
        } else {
            0.0
        };
        distance.is_finite()
            && distance / 9007199254740992.0 <= step
            && rem > error
            && rem < step - error
    };
    Limits {
        under,
        over,
        mismatch,
    }
}

pub(super) fn pattern_mismatch(o: &JsObject) -> bool {
    let Some(pattern) = attr(o, "pattern") else {
        return false;
    };
    if !tag(o, "INPUT")
        || !matches!(
            control_type(o).as_str(),
            "text" | "tel" | "email" | "password" | "search" | "url"
        )
    {
        return false;
    }
    let value = value(o);
    if value.is_empty() {
        return false;
    }
    // Validate the pattern before wrapping it so unmatched parentheses
    // cannot close the non-capturing group.
    let flags = regress::Flags {
        unicode: true,
        unicode_sets: true,
        ..Default::default()
    };
    let pattern = pattern.to_std_string_lossy();
    if regress::Regex::with_flags(&pattern, flags).is_err() {
        return false;
    }
    let Ok(re) = regress::Regex::with_flags(&format!("^(?:{pattern})$"), flags) else {
        return false;
    };
    let units = value.iter().collect::<Vec<_>>();
    let fails = |text: &[u16]| re.find_from_utf16(text, 0).next().is_none();
    if control_type(o) == "email" && has(o, "multiple") {
        units.split(|u| *u == 44).any(|part| {
            let part = JsString::from(part).trim();
            fails(&part.iter().collect::<Vec<_>>())
        })
    } else {
        fails(&units)
    }
}
