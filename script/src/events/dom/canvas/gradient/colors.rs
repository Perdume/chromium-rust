// CanvasStyle::ParseCanvasColorString and Color::GetColorInterpolationSpace.
// CSS colors are stored without premultiplying so transparent stops retain RGB.
use color::{ColorSpaceTag as Space, DynamicColor, HueDirection};

#[derive(Clone, Copy)]
pub(super) struct Color {
    pub value: DynamicColor,
    pub modern: bool,
}
pub(super) fn rgba(value: DynamicColor) -> [u8; 4] {
    let c = value.to_alpha_color::<color::Srgb>().to_rgba8();
    [c.r, c.g, c.b, c.a]
}
fn primitive(input: &str) -> Option<(usize, DynamicColor)> {
    if let Some(prefix) = input.get(..12)
        && prefix.eq_ignore_ascii_case("currentcolor")
    {
        return Some((12, color::parse_color("black").ok()?));
    }
    color::parse_color_prefix(input).ok()
}
fn percent(s: &str) -> Option<f32> {
    let n = s.strip_suffix('%')?.parse::<f32>().ok()?;
    (0.0..=100.).contains(&n).then_some(n / 100.)
}
fn weighted(s: &str) -> Option<((DynamicColor, Option<f32>), &str)> {
    let s = s.trim_start();
    let (end, value) = primitive(s)?;
    let rest = s[end..].trim_start();
    let (weight, rest) = rest.split_once(',').unwrap_or((rest, ""));
    let weight = weight.trim();
    let amount = if weight.is_empty() {
        None
    } else {
        Some(percent(weight)?)
    };
    Some(((value, amount), rest))
}
// Two-color CSS mixes use premultiplied interpolation within the mix.
// Other spaces and nested color expressions are not handled here.
fn mix(input: &str) -> Option<DynamicColor> {
    let (space, rest) = input.split_once(',')?;
    let mut parts = space.split_ascii_whitespace();
    if parts.next()? != "in" {
        return None;
    }
    let space = match parts.next()? {
        "srgb" => Space::Srgb,
        "srgb-linear" => Space::LinearSrgb,
        "oklab" => Space::Oklab,
        "lab" => Space::Lab,
        "hsl" => Space::Hsl,
        "oklch" => Space::Oklch,
        "lch" => Space::Lch,
        _ => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    let ((a, wa), rest) = weighted(rest)?;
    let ((b, wb), extra) = weighted(rest)?;
    if !extra.is_empty() || rest.trim_end().ends_with(',') {
        return None;
    }
    let wa = wa.unwrap_or(1. - wb.unwrap_or(0.5));
    let wb = wb.unwrap_or(1. - wa);
    let total = wa + wb;
    if total == 0. {
        return None;
    }
    let mut result = a
        .interpolate(b, space, HueDirection::Shorter)
        .eval(wb / total);
    result.components[3] *= total.min(1.);
    Some(result)
}
fn relative_rgb(input: &str) -> Option<DynamicColor> {
    let rest = input.trim_start().strip_prefix("from")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let (end, source) = primitive(rest)?;
    let mut out = source.convert(Space::Srgb);
    let channels = out.components;
    let channel = |s: &str, alpha: bool| -> Option<f32> {
        let scale = if alpha { 1. } else { 255. };
        let v = match s {
            "r" => channels[0] * 255. / scale,
            "g" => channels[1] * 255. / scale,
            "b" => channels[2] * 255. / scale,
            "alpha" => channels[3] / scale,
            _ if s.ends_with('%') => percent(s)?,
            _ => s.parse::<f32>().ok()? / scale,
        };
        v.is_finite().then_some(v.clamp(0., 1.))
    };
    let rest = &rest[end..];
    let (rgb, alpha) = rest
        .split_once('/')
        .map_or((rest, None), |(s, a)| (s, Some(a.trim())));
    let mut parts = rgb.split_ascii_whitespace();
    for c in &mut out.components[..3] {
        *c = channel(parts.next()?, false)?;
    }
    if parts.next().is_some() {
        return None;
    }
    if let Some(a) = alpha {
        out.components[3] = channel(a, true)?;
    }
    Some(out)
}
pub(super) fn parse(input: &str) -> Option<Color> {
    let s = input.trim_matches([' ', '\t', '\r', '\n', '\x0c']);
    if let Some((end, value)) = primitive(s)
        && end == s.len()
    {
        let legacy = matches!(value.cs, Space::Srgb | Space::Hsl | Space::Hwb)
            && !s
                .get(..6)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("color("))
            && value.flags.missing().is_empty();
        return Some(Color {
            value,
            modern: !legacy,
        });
    }
    let lower = s.strip_suffix(')')?.to_ascii_lowercase();
    let value = if let Some(m) = lower.strip_prefix("color-mix(") {
        mix(m)?
    } else {
        relative_rgb(lower.strip_prefix("rgb(")?)?
    };
    Some(Color {
        value,
        modern: true,
    })
}
