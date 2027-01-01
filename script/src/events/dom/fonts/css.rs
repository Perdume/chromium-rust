// FontFaceDescriptors and inline @font-face rules. cssparser skips nested
// blocks, comments and quoted delimiters while splitting declarations.
use super::*;
use cssparser::ToCss;
pub(super) fn serialize(name: &str) -> String {
    if family(name).as_deref() != Some(name)
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "inherit"
                | "unset"
                | "initial"
                | "default"
                | "revert"
                | "revert-layer"
                | "sans-serif"
                | "serif"
                | "monospace"
                | "cursive"
                | "fantasy"
                | "system-ui"
        )
    {
        Token::QuotedString(name.into()).to_css_string()
    } else {
        name.into()
    }
}
// CSS feature tags are case-sensitive strings of four printable ASCII bytes.
fn settings(input: &str, variation: bool) -> Option<String> {
    let values = Parser::new(input)
        .parse_comma_separated::<_, _, ()>(|p| {
            let tag = p.expect_string_cloned()?;
            if tag.len() != 4 || !tag.bytes().all(|c| (32..=126).contains(&c)) {
                return Err(cssparser::ParseError::custom(()));
            }
            let value = if variation {
                p.expect_number()?
            } else if p.is_exhausted() || p.try_parse(|p| p.expect_ident_matching("on")).is_ok() {
                1.
            } else if p.try_parse(|p| p.expect_ident_matching("off")).is_ok() {
                0.
            } else {
                p.expect_integer()? as f32
            };
            if !value.is_finite() || !variation && value < 0. {
                return Err(cssparser::ParseError::custom(()));
            }
            Ok(format!(
                "{} {value}",
                Token::QuotedString(tag).to_css_string()
            ))
        })
        .ok()?;
    Some(values.join(", "))
}
pub(super) fn features(input: &str) -> Vec<harfrust::Feature> {
    Parser::new(input)
        .parse_comma_separated::<_, _, ()>(|p| {
            let text = p.expect_string_cloned()?;
            let tag = text
                .as_bytes()
                .try_into()
                .map_err(|_| cssparser::ParseError::custom(()))?;
            Ok(harfrust::Feature::new(
                harfrust::Tag::new(tag),
                p.expect_integer()? as u32,
                ..,
            ))
        })
        .unwrap_or_default()
}
use cssparser::{Delimiter, Parser, Token, UnicodeRange};

pub(super) const KEYS: [&str; 13] = [
    "ascentOverride",
    "descentOverride",
    "display",
    "featureSettings",
    "lineGapOverride",
    "sizeAdjust",
    "stretch",
    "style",
    "unicodeRange",
    "variant",
    "variationSettings",
    "weight",
    "width",
];
fn canonical(k: &str) -> &str {
    if k == "width" { "stretch" } else { k }
}
pub(super) fn family(input: &str) -> Option<String> {
    let mut parser = Parser::new(input);
    let value = if let Ok(s) = parser.try_parse(|p| p.expect_string_cloned()) {
        s.to_string()
    } else {
        let mut words = vec![];
        while let Ok(s) = parser.try_parse(|p| p.expect_ident_cloned()) {
            words.push(s.to_string())
        }
        words.join(" ")
    };
    (!value.is_empty() && parser.is_exhausted()).then_some(value)
}
// AtRuleDescriptorParser::ConsumeFontFaceSrc skips an invalid source up to
// the next top-level comma. A valid format hint is not a byte signature.
pub(super) fn sources(input: &str, base: Option<&url::Url>) -> Option<Vec<String>> {
    let items = Parser::new(input).parse_comma_separated_ignoring_errors::<_, _, ()>(|p| {
        if let Ok(url) = p.try_parse(|p| p.expect_url()) {
            let explicit = p
                .try_parse(|p| p.expect_function_matching("format"))
                .is_ok();
            if explicit {
                p.parse_nested_block(|p| {
                    let (name, quoted) = match p.next()? {
                        Token::Ident(s) => (s, false),
                        Token::QuotedString(s) => (s, true),
                        _ => return Err(cssparser::ParseError::custom(())),
                    };
                    blink_font_support::source_format(name, quoted)
                        .then_some(())
                        .ok_or_else(|| cssparser::ParseError::custom(()))
                })?;
            }
            // ConsumeFontFaceSrcURI requires at least one tech keyword.
            // A rejected member skips only its URL, including any nested commas.
            if p.try_parse(|p| p.expect_function_matching("tech")).is_ok() {
                p.parse_nested_block(|p| {
                    loop {
                        if !blink_font_support::technology(p.expect_ident()?) {
                            return Err(cssparser::ParseError::custom(()));
                        }
                        if p.is_exhausted() {
                            return Ok(());
                        }
                        p.expect_comma()?;
                    }
                })?;
            }
            let parsed = url::Url::options()
                .base_url(base)
                .parse(&url)
                .ok()
                .filter(|url| {
                    explicit
                        || url.scheme() == "data"
                        || !url.as_str().to_ascii_lowercase().ends_with(".eot")
                });
            Ok(parsed.map(String::from))
        } else {
            p.expect_function_matching("local")?;
            p.parse_nested_block::<_, _, ()>(|p| {
                if p.try_parse(|p| p.expect_string_cloned()).is_err() {
                    p.expect_ident()?;
                    while !p.is_exhausted() {
                        p.expect_ident()?;
                    }
                }
                Ok(())
            })?;
            Ok(None)
        }
    });
    if items.is_empty() {
        return None;
    }
    // next_source pops the next candidate from the end.
    Some(items.into_iter().rev().flatten().collect())
}
#[derive(Clone, Default)]
pub(super) struct Descriptors {
    values: BTreeMap<String, String>,
    pub axes: selection::Capabilities,
}
impl Descriptors {
    pub fn get(&self, k: &str) -> &str {
        self.values
            .get(canonical(k))
            .map(String::as_str)
            .unwrap_or(match k {
                "display" => "auto",
                "sizeAdjust" => "100%",
                "unicodeRange" => "U+0-10FFFF",
                _ => "normal",
            })
    }
    pub fn range(&self) -> Vec<UnicodeRange> {
        parse_ranges(self.get("unicodeRange")).unwrap_or_default()
    }
    pub fn factor(&self, key: &str) -> Option<f32> {
        percentage(self.get(key))
    }
    pub fn set(&mut self, key: &str, input: &str) -> bool {
        let key = canonical(key);
        let mut value = input.trim().to_ascii_lowercase();
        let v = value.as_str();
        let ok = match key {
            "style" | "weight" | "stretch" => {
                let Some(range) = axis_range(key, v) else {
                    return false;
                };
                match key {
                    "style" => self.axes.slope = range,
                    "weight" => self.axes.weight = range,
                    _ => self.axes.width = range,
                }
                true
            }
            "display" => matches!(v, "auto" | "block" | "swap" | "fallback" | "optional"),
            "unicodeRange" => {
                let Some(ranges) = parse_ranges(v) else {
                    return false;
                };
                value = ranges
                    .into_iter()
                    .map(|r| {
                        if r.start == r.end {
                            format!("U+{:X}", r.start)
                        } else {
                            format!("U+{:X}-{:X}", r.start, r.end)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                true
            }
            "ascentOverride" | "descentOverride" | "lineGapOverride" => {
                v == "normal" || percentage(v).is_some()
            }
            "sizeAdjust" => percentage(v).is_some(),
            "variant" => matches!(v, "normal" | "small-caps"),
            "variationSettings" | "featureSettings" if v != "normal" => {
                let Some(settings) = settings(input, key == "variationSettings") else {
                    return false;
                };
                value = settings;
                true
            }
            "variationSettings" | "featureSettings" => true,
            _ => false,
        };
        if ok {
            self.values.insert(key.into(), value);
        }
        ok
    }
}
pub(in crate::events::dom) const STRETCH: [&str; 9] = [
    "ultra-condensed",
    "extra-condensed",
    "condensed",
    "semi-condensed",
    "normal",
    "semi-expanded",
    "expanded",
    "extra-expanded",
    "ultra-expanded",
];

pub(in crate::events::dom) fn keyword_width(s: &str) -> Option<i16> {
    let i = STRETCH.iter().position(|keyword| *keyword == s)?;
    Some([200, 250, 300, 350, 400, 450, 500, 600, 800][i])
}

pub(in crate::events::dom) fn angle(p: &mut Parser) -> Result<i16, ()> {
    let Token::Dimension { value, unit, .. } = p.next().map_err(|_| ())? else {
        return Err(());
    };
    let degrees = match unit.to_ascii_lowercase().as_str() {
        "deg" => *value,
        "turn" => value * 360.,
        "grad" => value * 0.9,
        "rad" => value.to_degrees(),
        _ => return Err(()),
    };
    (-90.0..=90.)
        .contains(&degrees)
        .then(|| fixed(degrees))
        .ok_or(())
}

fn axis_range(key: &str, value: &str) -> Option<[i16; 2]> {
    let mut p = Parser::new(value);
    if key == "style" && !matches!(value, "normal" | "auto" | "italic" | "oblique") {
        p.expect_ident_matching("oblique").ok()?;
    }
    if key == "stretch"
        && let Some(width) = keyword_width(value)
    {
        return Some([width; 2]);
    }
    let read = |p: &mut Parser| -> Option<i16> {
        match key {
            "style" => angle(p).ok(),
            "weight" => {
                let n = p.expect_number().ok()?;
                (1.0..=1000.).contains(&n).then(|| fixed(n))
            }
            _ => {
                // Avoid rounding down exact quarter-percent values when
                // converting cssparser's fractional unit_value back to %.
                p.skip_whitespace();
                let start = p.position();
                p.expect_percentage().ok()?;
                let n = p.slice_from(start).strip_suffix('%')?.parse::<f32>().ok()?;
                (n.is_finite() && n >= 0.).then(|| fixed(n))
            }
        }
    };
    let start = match (key, value) {
        ("style", "normal" | "auto") => return Some([0; 2]),
        ("style", "italic" | "oblique") => return Some([ITALIC; 2]),
        ("weight", "normal" | "auto") => return Some([400 * 4; 2]),
        ("weight", "bold") => return Some([700 * 4; 2]),
        ("stretch", "auto") => return Some([100 * 4; 2]),
        _ => read(&mut p)?,
    };
    let end = if p.is_exhausted() {
        start
    } else {
        read(&mut p)?
    };
    p.is_exhausted().then_some([start.min(end), start.max(end)])
}
fn percentage(s: &str) -> Option<f32> {
    let mut p = Parser::new(s);
    let value = p.expect_percentage().ok()?;
    (value.is_finite() && value >= 0. && p.is_exhausted()).then_some(value)
}
fn parse_ranges(s: &str) -> Option<Vec<UnicodeRange>> {
    Parser::new(s)
        .parse_comma_separated::<_, _, ()>(|p| Ok(UnicodeRange::parse(p)?))
        .ok()
}

fn rule(p: &mut Parser, base: Option<&url::Url>) -> Option<Face> {
    let mut name = None;
    let mut urls = None;
    let mut descriptors = Descriptors::default();
    while !p.is_exhausted() {
        let _ = p.parse_until_after::<_, _, ()>(Delimiter::Semicolon, |d| {
            let k = d.expect_ident_cloned()?.to_ascii_lowercase();
            d.expect_colon()?;
            let start = d.position();
            while d.next().is_ok() {}
            let v = d.slice_from(start);
            match k.as_str() {
                "font-family" => {
                    if let Some(value) = family(v) {
                        name = Some(value)
                    }
                }
                "src" => {
                    if let Some(value) = sources(v, base) {
                        urls = Some(value)
                    }
                }
                other => {
                    let name = match other {
                        "font-weight" => "weight",
                        "font-style" => "style",
                        "font-stretch" | "font-width" => "stretch",
                        "font-feature-settings" => "featureSettings",
                        "font-variation-settings" => "variationSettings",
                        "font-display" => "display",
                        "ascent-override" => "ascentOverride",
                        "descent-override" => "descentOverride",
                        "line-gap-override" => "lineGapOverride",
                        "size-adjust" => "sizeAdjust",
                        "unicode-range" => "unicodeRange",
                        _ => return Ok(()),
                    };
                    descriptors.set(name, v);
                }
            }
            Ok(())
        });
    }
    Some(Face::new(name?, descriptors, urls?))
}
pub(super) fn face_rule(input: &str, base: &url::Url) -> Option<Face> {
    rule(&mut Parser::new(input), Some(base))
}

#[test]
#[ignore = "requires upstream/compare-font-tech.sh"]
fn blink_tech() {
    let rows = std::fs::read_to_string(std::env::var("BLINK_TECH_VECTORS").unwrap()).unwrap();
    let mut differences = Vec::new();
    for row in rows.lines() {
        let (tag, text) = row.split_once(' ').unwrap();
        let hint = if tag.starts_with('t') {
            format!("tech({text})")
        } else {
            format!("format(\"{text}\")")
        };
        let candidates = sources(&format!("url(https://example.test/font) {hint}"), None);
        let accepted = candidates.is_some_and(|urls| urls.len() == 1);
        if accepted != tag.ends_with('1') {
            assert!(!accepted, "Rust accepted a rejected source {row}");
            differences.push(text);
        }
    }
    assert_eq!(rows.lines().count(), 4128);
    assert_eq!(
        differences,
        [
            "features-aat",
            "color-colrv0",
            "color-colrv1",
            "color-sbix",
            "color-cbdt",
            "palettes"
        ]
    );
    println!(
        "Blink font sources: {} matched, {} unsupported backend features",
        rows.lines().count() - differences.len(),
        differences.len()
    );
}
