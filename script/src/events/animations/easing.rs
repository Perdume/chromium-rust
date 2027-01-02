// CSS Easing Functions for effect-level progress. Only validated, reserialized
// names and numeric parameters may enter a private animation shorthand.
use cssparser::{Parser, Token};

pub(super) fn parse(text: &str) -> Option<String> {
    let mut p = Parser::new(text);
    let result = match p.next().ok()?.clone() {
        Token::Ident(s) => match s.to_ascii_lowercase().as_str() {
            "step-start" => "steps(1, start)".into(),
            "step-end" => "steps(1)".into(),
            name @ ("linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out") => name.to_owned(),
            _ => return None,
        },
        Token::Function(name) => p
            .parse_nested_block(|p| -> Result<String, cssparser::ParseError<()>> {
                if name.eq_ignore_ascii_case("cubic-bezier") {
                    let mut v = [0f32; 4];
                    for (i, n) in v.iter_mut().enumerate() {
                        if i > 0 {
                            p.expect_comma()?;
                        }
                        *n = p.expect_number()?;
                        if !n.is_finite() || (i % 2 == 0 && !(0.0..=1.0).contains(n)) {
                            return Err(p.new_error_for_next_token());
                        }
                    }
                    let [a, b, c, d] = v;
                    Ok(format!("cubic-bezier({a}, {b}, {c}, {d})"))
                } else if name.eq_ignore_ascii_case("steps") {
                    let n = p.expect_integer()?;
                    if n < 1 {
                        return Err(p.new_error_for_next_token());
                    }
                    if p.is_exhausted() {
                        return Ok(format!("steps({n})"));
                    }
                    p.expect_comma()?;
                    match p.expect_ident()?.to_ascii_lowercase().as_str() {
                        "end" => Ok(format!("steps({n})")),
                        pos @ ("start" | "jump-start" | "jump-end" | "jump-both" | "jump-none")
                            if pos != "jump-none" || n > 1 =>
                        {
                            Ok(format!("steps({n}, {pos})"))
                        }
                        _ => Err(p.new_error_for_next_token()),
                    }
                } else {
                    Err(p.new_error_for_next_token())
                }
            })
            .ok()?,
        _ => return None,
    };
    p.expect_exhausted().ok()?;
    Some(result)
}

pub(super) fn apply(text: &str, x: f64, before: bool) -> f64 {
    let curve = match text {
        "ease" => [0.25, 0.1, 0.25, 1.],
        "ease-in" => [0.42, 0., 1., 1.],
        "ease-out" => [0., 0., 0.58, 1.],
        "ease-in-out" => [0.42, 0., 0.58, 1.],
        _ if text.starts_with("steps(") => {
            let mut parts = text[6..].trim_end_matches(')').split(',').map(str::trim);
            let n = parts
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(1.);
            let pos = parts.next().unwrap_or("end");
            let mut step = (x * n).floor();
            if matches!(pos, "start" | "jump-start" | "jump-both") {
                step += 1.
            }
            if before && (x * n).fract() == 0. {
                step -= 1.
            }
            let jumps = match pos {
                "jump-none" => n - 1.,
                "jump-both" => n + 1.,
                _ => n,
            };
            return (step / jumps).clamp(0., 1.);
        }
        _ if text.starts_with("cubic-bezier(") => {
            let values = text[13..]
                .trim_end_matches(')')
                .split(',')
                .filter_map(|v| v.trim().parse::<f64>().ok())
                .collect::<Vec<_>>();
            let Ok(c) = <[f64; 4]>::try_from(values) else {
                return x;
            };
            c
        }
        _ => return x,
    };
    if x == 0. || x == 1. {
        return x;
    }
    let cubic = |t: f64, a: f64, b: f64| 3. * (1. - t) * t * ((1. - t) * a + t * b) + t * t * t;
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..40 {
        let mid = (lo + hi) * 0.5;
        if cubic(mid, curve[0], curve[2]) < x {
            lo = mid
        } else {
            hi = mid
        }
    }
    cubic((lo + hi) * 0.5, curve[1], curve[3])
}
