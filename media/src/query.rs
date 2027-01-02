// Rust translations of Blink's MediaQueryParser, ConditionalExpNode,
// MediaQuery::Serialize and MediaQueryEvaluator. See upstream/NOTICES.
use super::{Dimension, Media, Result, Value};
use cssparser::{Delimiter, ParseError, Parser, Token};

// General-enclosed expressions have an unknown value, even when negated.
// False dominates AND, true dominates OR.
#[derive(Clone, Copy, PartialEq)]
enum Truth {
    Yes,
    No,
    Unknown,
}
use Truth::*;

impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Yes } else { No }
    }
}
impl Truth {
    fn not(self) -> Self {
        match self {
            Yes => No,
            No => Yes,
            Unknown => Unknown,
        }
    }
    fn and(self, rhs: Self) -> Self {
        match (self, rhs) {
            (No, _) | (_, No) => No,
            (Yes, Yes) => Yes,
            _ => Unknown,
        }
    }
    fn or(self, rhs: Self) -> Self {
        self.not().and(rhs.not()).not()
    }
}

type Evaluated = (Truth, String);
fn invalid<T>() -> Result<T> {
    Err(ParseError::unexpected_token())
}
fn word(p: &mut Parser<'_>, value: &str) -> bool {
    p.try_parse(|q| q.expect_ident_matching(value)).is_ok()
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}
impl Op {
    fn parse(p: &mut Parser<'_>) -> Result<Self> {
        let Token::Delim(ch @ ('<' | '>' | '=')) = *p.next()? else {
            return invalid();
        };
        if ch == '=' {
            return Ok(Self::Eq);
        }
        let eq = p
            .try_parse(|q| match q.next_including_whitespace()? {
                Token::Delim('=') => Ok(()),
                _ => invalid::<()>(),
            })
            .is_ok();
        Ok(match (ch, eq) {
            ('<', true) => Self::Le,
            ('<', false) => Self::Lt,
            (_, true) => Self::Ge,
            _ => Self::Gt,
        })
    }
    fn reverse(self) -> Self {
        match self {
            Self::Ge => Self::Le,
            Self::Le => Self::Ge,
            Self::Lt => Self::Gt,
            Self::Gt => Self::Lt,
            Self::Eq => Self::Eq,
        }
    }
    fn text(self) -> &'static str {
        match self {
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Eq => "=",
            Self::Ge => ">=",
            Self::Gt => ">",
        }
    }
    fn check(self, actual: f64, target: f64, layout: bool) -> Truth {
        if target < 0. {
            return matches!(self, Self::Ge | Self::Gt).into();
        }
        // Blink uses LayoutUnit::Epsilon only for non-strict comparisons.
        let epsilon = if layout { 1. / 64. } else { 0. };
        match self {
            Self::Le => actual <= target + epsilon,
            Self::Ge => actual >= target - epsilon,
            Self::Eq => (actual - target).abs() <= epsilon,
            Self::Lt => actual < target,
            Self::Gt => actual > target,
        }
        .into()
    }
}

enum Target {
    Keyword(String),
    Number(Value),
    Ratio(f64, f64),
}
impl Media {
    fn target(self, p: &mut Parser<'_>) -> Result<(Target, String)> {
        p.skip_whitespace();
        let start = p.position();
        if let Ok(ident) = p.try_parse(|q| q.expect_ident_cloned()) {
            let name = ident.to_ascii_lowercase();
            return Ok((Target::Keyword(name.clone()), name));
        }
        let a = self.atom(p, 0)?;
        let target = if p.try_parse(|q| q.expect_delim('/')).is_ok() {
            let b = self.atom(p, 0)?;
            if a.kind != Dimension::Scalar
                || b.kind != Dimension::Scalar
                || a.number < 0.
                || b.number < 0.
            {
                return invalid();
            }
            Target::Ratio(a.number, b.number)
        } else {
            Target::Number(a)
        };
        Ok((target, p.slice_from(start).trim().to_ascii_lowercase()))
    }

    fn keyword(self, name: &str) -> Option<&'static str> {
        Some(match name {
            "orientation" => {
                if self.width > self.height {
                    "landscape"
                } else {
                    "portrait"
                }
            }
            "pointer" | "any-pointer" => "fine",
            "hover" | "any-hover" => "hover",
            "display-mode" => "browser",
            "prefers-color-scheme" => "light",
            "prefers-reduced-motion" | "prefers-reduced-transparency" | "prefers-contrast" => {
                "no-preference"
            }
            "forced-colors" | "inverted-colors" => "none",
            "color-gamut" => "srgb",
            "update" => "fast",
            "overflow-block" | "overflow-inline" => "scroll",
            "dynamic-range" | "video-dynamic-range" => "standard",
            _ => return None,
        })
    }

    fn number(self, name: &str) -> Option<f64> {
        Some(match name {
            "width" | "device-width" => self.width as f64,
            "height" | "device-height" => self.height as f64,
            "resolution" | "-webkit-device-pixel-ratio" => self.dpr as f64,
            "color" => 8.,
            "color-index" | "monochrome" | "grid" => 0.,
            _ => return None,
        })
    }

    fn compare(self, name: &str, op: Op, input: &(Target, String), colon: bool) -> Truth {
        let (target, text) = input;
        if let Some(actual) = self.keyword(name) {
            let Target::Keyword(word) = target else {
                return Unknown;
            };
            if !colon || op != Op::Eq {
                return Unknown;
            }
            if word == actual {
                return Yes;
            }
            // Invalid keywords are unknown, not false under negation.
            return match (name, word.as_str()) {
                ("orientation", "portrait" | "landscape")
                | ("pointer" | "any-pointer", "none" | "coarse")
                | ("hover" | "any-hover", "none")
                | (
                    "display-mode",
                    "fullscreen"
                    | "standalone"
                    | "minimal-ui"
                    | "picture-in-picture"
                    | "window-controls-overlay"
                    | "tabbed"
                    | "unframed",
                )
                | ("prefers-color-scheme", "dark")
                | ("prefers-reduced-motion" | "prefers-reduced-transparency", "reduce")
                | ("prefers-contrast", "more" | "less" | "custom")
                | ("forced-colors", "active")
                | ("inverted-colors", "inverted")
                | ("color-gamut", "p3" | "rec2020")
                | ("update", "none" | "slow")
                | ("overflow-block", "none" | "paged")
                | ("overflow-inline", "none")
                | ("dynamic-range" | "video-dynamic-range", "high") => No,
                _ => Unknown,
            };
        }
        if matches!(name, "aspect-ratio" | "device-aspect-ratio") {
            let (num, den) = match *target {
                Target::Ratio(n, d) => (n, d),
                Target::Number(a) if a.kind == Dimension::Scalar && a.number >= 0. => {
                    (a.number, 1.)
                }
                _ => return Unknown,
            };
            return op.check(
                self.width.trunc() as f64 * den,
                self.height.trunc() as f64 * num,
                true,
            );
        }
        let Some(actual) = self.number(name) else {
            return Unknown;
        };
        let Target::Number(value) = target else {
            return Unknown;
        };
        let n = value.number;
        match name {
            "width" | "height" | "device-width" | "device-height"
                if value.kind == Dimension::Length
                    || (value.kind == Dimension::Scalar && n == 0.) =>
            {
                op.check(actual, n, true)
            }
            "resolution" if value.kind == Dimension::Resolution => {
                let adjust = |n: f32| {
                    if text.ends_with("dpcm") {
                        ((0.5 + 100. * n).floor() / 100.) as f64
                    } else {
                        n as f64
                    }
                };
                op.check(adjust(self.dpr), adjust(n as f32), false)
            }
            "-webkit-device-pixel-ratio" if value.kind == Dimension::Scalar => {
                op.check(actual, n, false)
            }
            "color" | "color-index" | "monochrome" | "grid"
                if value.kind == Dimension::Scalar && n.fract() == 0. =>
            {
                op.check(actual, n, false)
            }
            _ => Unknown,
        }
    }

    fn feature(self, p: &mut Parser<'_>) -> Result<Evaluated> {
        if let Ok(ident) = p.try_parse(|q| q.expect_ident_cloned()) {
            let name = ident.to_ascii_lowercase();
            if p.is_exhausted() {
                let value = if let Some(n) = self.number(&name) {
                    (n != 0.).into()
                } else if let Some(s) = self.keyword(&name) {
                    (!matches!(s, "none" | "no-preference")).into()
                } else if matches!(name.as_str(), "aspect-ratio" | "device-aspect-ratio") {
                    Yes
                } else {
                    Unknown
                };
                return Ok((value, name));
            }
            if p.try_parse(|q| q.expect_colon()).is_ok() {
                let (op, base) = if let Some(key) = name.strip_prefix("min-") {
                    (Op::Ge, key)
                } else if let Some(key) = name.strip_prefix("max-") {
                    (Op::Le, key)
                } else if name == "-webkit-min-device-pixel-ratio" {
                    (Op::Ge, "-webkit-device-pixel-ratio")
                } else if name == "-webkit-max-device-pixel-ratio" {
                    (Op::Le, "-webkit-device-pixel-ratio")
                } else {
                    (Op::Eq, name.as_str())
                };
                let target = self.target(p)?;
                return Ok((
                    self.compare(base, op, &target, true),
                    format!("{name}: {}", target.1),
                ));
            }
            let op = Op::parse(p)?;
            let target = self.target(p)?;
            return Ok((
                self.compare(&name, op, &target, false),
                format!("{name} {} {}", op.text(), target.1),
            ));
        }
        let left = self.target(p)?;
        let first = Op::parse(p)?;
        let name = p.expect_ident_cloned()?.to_ascii_lowercase();
        let mut text = format!("{} {} {name}", left.1, first.text());
        let mut truth = self.compare(&name, first.reverse(), &left, false);
        if !p.is_exhausted() {
            let last = Op::parse(p)?;
            if first == Op::Eq
                || last == Op::Eq
                || first.text().as_bytes()[0] != last.text().as_bytes()[0]
            {
                return invalid();
            }
            let right = self.target(p)?;
            truth = truth.and(self.compare(&name, last, &right, false));
            text.push_str(&format!(" {} {}", last.text(), right.1));
        }
        Ok((truth, text))
    }

    fn term(self, p: &mut Parser<'_>, depth: u8) -> Result<Evaluated> {
        if depth > 32 {
            return invalid();
        }
        p.expect_parenthesis_block()?;
        let (value, text) = p.parse_nested_block(|q| {
            let start = q.position();
            if let Ok(feature) = q.try_parse(|inner| inner.parse_entirely(|x| self.feature(x))) {
                return Ok(feature);
            }
            if let Ok(expression) =
                q.try_parse(|inner| inner.parse_entirely(|x| self.condition(x, depth + 1, true)))
            {
                return Ok(expression);
            }
            while q.next().is_ok() {}
            Ok((Unknown, q.slice_from(start).trim().to_string()))
        })?;
        Ok((value, format!("({text})")))
    }

    fn condition(self, p: &mut Parser<'_>, depth: u8, allow_or: bool) -> Result<Evaluated> {
        if word(p, "not") {
            let (v, text) = self.term(p, depth)?;
            return Ok((v.not(), format!("not {text}")));
        }
        let (mut value, mut text) = self.term(p, depth)?;
        let join = if word(p, "and") {
            "and"
        } else if allow_or && word(p, "or") {
            "or"
        } else {
            return Ok((value, text));
        };
        loop {
            let (rhs, expr) = self.term(p, depth)?;
            value = if join == "or" {
                value.or(rhs)
            } else {
                value.and(rhs)
            };
            text.push_str(&format!(" {join} {expr}"));
            if !word(p, join) {
                break;
            }
        }
        Ok((value, text))
    }

    pub(super) fn size_condition(self, p: &mut Parser<'_>) -> Result<bool> {
        self.condition(p, 0, true).map(|(v, _)| v == Yes)
    }

    fn query(self, p: &mut Parser<'_>) -> Result<Evaluated> {
        let state = p.state();
        let prefix = if word(p, "not") {
            "not "
        } else if word(p, "only") {
            "only "
        } else {
            ""
        };
        if let Ok(ident) = p.try_parse(|q| q.expect_ident_cloned()) {
            let name = ident.to_ascii_lowercase();
            if matches!(name.as_str(), "not" | "only" | "and" | "or" | "layer") {
                return invalid();
            }
            let mut matches = Truth::from(matches!(name.as_str(), "all" | "screen"));
            let mut text = format!("{prefix}{name}");
            if word(p, "and") {
                let (condition, expr) = self.condition(p, 0, false)?;
                matches = matches.and(condition);
                text = if text == "all" {
                    expr
                } else {
                    format!("{text} and {expr}")
                };
            }
            if prefix == "not " {
                matches = matches.not();
            }
            return Ok((matches, text));
        }
        p.reset(&state);
        self.condition(p, 0, true)
    }

    pub fn evaluate(self, media: &str) -> (bool, String) {
        let (matches, items) = self.evaluate_list(media);
        (matches, items.join(", "))
    }
    pub fn evaluate_list(self, media: &str) -> (bool, Vec<String>) {
        let mut p = Parser::new(media);
        if p.is_exhausted() {
            return (true, Vec::new());
        }
        let mut any = false;
        let mut items = Vec::new();
        loop {
            match p.parse_until_before(Delimiter::Comma, |q| self.query(q)) {
                Ok((value, text)) => {
                    any |= value == Yes;
                    items.push(text);
                }
                Err(_) => items.push("not all".into()),
            }
            if p.next().is_err() {
                break;
            }
        }
        (any, items)
    }
    pub fn matches(self, media: &str) -> bool {
        self.evaluate(media).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn range_serialization_and_recovery() {
        let v = Media {
            width: 800.,
            height: 500.,
            dpr: 1.5,
        };
        assert_eq!(
            v.evaluate("::, ALL and (500PX<width<= 50em),"),
            (true, "not all, (500px < width <= 50em), not all".into())
        );
        assert!(v.matches("only screen and (aspect-ratio: 8/5) and (min-resolution:144dpi)"));
        assert!(v.matches("not (orientation: portrait)"));
        assert!(!v.matches("not (orientation: invalid)"));
        assert!(!v.matches("(200px < width > 300px)"));
        assert!(v.matches("(width > -1px)"));
        assert_eq!(v.size("(500px < width <= 900px) 35vw, 100vw", None), 280.);
        assert_eq!(
            v.size("(resolution:calc(96dpi + 0.5x)) 60vw, 100vw", None),
            480.
        );
    }

    #[test]
    #[ignore = "run upstream/compare-media.sh with verified Blink sources"]
    fn compare_media() {
        let path = std::env::var("BLINK_MEDIA_VECTORS").unwrap();
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(bytes.len(), 100_000 * 40);
        for (i, row) in bytes.as_chunks::<40>().0.iter().enumerate() {
            let get =
                |offset: usize| u64::from_le_bytes(row[offset..offset + 8].try_into().unwrap());
            let a = f64::from_bits(get(0));
            let b = f64::from_bits(get(8));
            let op = [Op::Lt, Op::Le, Op::Eq, Op::Ge, Op::Gt][get(16) as usize];
            assert_eq!(
                op.check(a, b, false) == Yes,
                get(24) != 0,
                "CompareValue {i}"
            );
            assert_eq!(
                op.check(a, b, true) == Yes,
                get(32) != 0,
                "CompareDoubleValue {i}"
            );
        }
        println!("200,000 matching Blink media feature comparison results");
    }
    #[test]
    fn blink_evaluator_groups() {
        let rows: Vec<(f32, f32, String, bool)> =
            serde_json::from_str(include_str!("../../tests/upstream/media.json")).unwrap();
        assert_eq!(rows.len(), 181);
        for (width, height, input, expected) in rows {
            let view = Media {
                width,
                height,
                dpr: 2.,
            };
            assert_eq!(
                view.matches(&input),
                expected,
                "{input} at {width}x{height}"
            );
        }
    }
}
