// Rust port of SizesAttributeParser and SizesMathFunctionParser.
// See upstream/NOTICES. cssparser supplies CSS tokens and block boundaries.
use cssparser::{Delimiter, ParseError, Parser, Token};

type Result<T> = std::result::Result<T, ParseError<()>>;

#[derive(Clone, Copy)]
pub(super) struct Media {
    pub width: f32,
    pub height: f32,
    pub dpr: f32,
}

// Keep lengths distinct from scalar factors through every nested operation.
#[derive(Clone, Copy)]
struct Value {
    number: f64,
    length: bool,
}

impl Media {
    fn unit(self, unit: &str) -> Option<f64> {
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        Some(match unit.to_ascii_lowercase().as_str() {
            "px" => 1.,
            "in" => 96.,
            "cm" => 96. / 2.54,
            "mm" => 96. / 25.4,
            "q" => 96. / 101.6,
            "pt" => 96. / 72.,
            "pc" | "em" | "rem" => 16.,
            "vw" | "vi" | "svw" | "lvw" | "dvw" => w / 100.,
            "vh" | "vb" | "svh" | "lvh" | "dvh" => h / 100.,
            "vmin" => w.min(h) / 100.,
            "vmax" => w.max(h) / 100.,
            _ => return None,
        })
    }
    fn atom(self, p: &mut Parser<'_>, depth: u8) -> Result<Value> {
        if depth > 32 {
            return Err(ParseError::unexpected_token());
        }
        match p.next()?.clone() {
            Token::Dimension { value, unit, .. } => Ok(Value {
                number: f64::from(value)
                    * self.unit(&unit).ok_or_else(ParseError::unexpected_token)?,
                length: true,
            }),
            Token::Number { value, .. } => Ok(Value {
                number: f64::from(value),
                length: false,
            }),
            Token::ParenthesisBlock => p.parse_nested_block(|q| self.sum(q, depth + 1)),
            Token::Function(name) => p.parse_nested_block(|q| {
                let name = name.to_ascii_lowercase();
                if name == "calc" {
                    return self.sum(q, depth + 1);
                }
                if !matches!(name.as_str(), "min" | "max" | "clamp") {
                    return Err(ParseError::unexpected_token());
                }
                let args = q.parse_comma_separated(|inner| self.sum(inner, depth + 1))?;
                let first = args[0];
                if args.iter().any(|arg| arg.length != first.length) {
                    return Err(ParseError::unexpected_token());
                }
                let number = match name.as_str() {
                    "min" => args.iter().fold(first.number, |n, v| n.min(v.number)),
                    "max" => args.iter().fold(first.number, |n, v| n.max(v.number)),
                    "clamp" if args.len() == 3 => {
                        first.number.max(args[1].number.min(args[2].number))
                    }
                    _ => return Err(ParseError::unexpected_token()),
                };
                Ok(Value { number, ..first })
            }),
            _ => Err(ParseError::unexpected_token()),
        }
    }
    fn product(self, p: &mut Parser<'_>, depth: u8) -> Result<Value> {
        let mut result = self.atom(p, depth)?;
        loop {
            let divide = if p.try_parse(|q| q.expect_delim('*')).is_ok() {
                false
            } else if p.try_parse(|q| q.expect_delim('/')).is_ok() {
                true
            } else {
                break;
            };
            let factor = self.atom(p, depth)?;
            if divide {
                if factor.length || factor.number == 0. {
                    return Err(ParseError::unexpected_token());
                }
                result.number /= factor.number;
            } else {
                if factor.length && result.length {
                    return Err(ParseError::unexpected_token());
                }
                result.length |= factor.length;
                result.number *= factor.number;
            }
        }
        Ok(result)
    }
    fn sum(self, p: &mut Parser<'_>, depth: u8) -> Result<Value> {
        let mut result = self.product(p, depth)?;
        loop {
            let sign = if p.try_parse(|q| q.expect_delim('+')).is_ok() {
                1.
            } else if p.try_parse(|q| q.expect_delim('-')).is_ok() {
                -1.
            } else {
                break;
            };
            let term = self.product(p, depth)?;
            if term.length != result.length {
                return Err(ParseError::unexpected_token());
            }
            result.number += sign * term.number;
        }
        Ok(result)
    }
    fn length(self, p: &mut Parser<'_>) -> Result<f32> {
        let start = p.state();
        let math = match p.next()? {
            Token::Dimension { .. } => false,
            Token::Number { value: 0., .. } => return Ok(0.),
            Token::Function(_) => true,
            _ => return Err(ParseError::unexpected_token()),
        };
        p.reset(&start);
        let value = self.atom(p, 0)?;
        if !value.length || !value.number.is_finite() || (!math && value.number < 0.) {
            return Err(ParseError::unexpected_token());
        }
        Ok(value.number.clamp(0., f32::MAX as f64) as f32)
    }
    fn feature(self, p: &mut Parser<'_>) -> Result<bool> {
        let name = p.expect_ident_cloned()?.to_ascii_lowercase();
        p.expect_colon()?;
        if name == "orientation" {
            let orientation = if self.width > self.height {
                "landscape"
            } else {
                "portrait"
            };
            return Ok(p.expect_ident()?.eq_ignore_ascii_case(orientation));
        }
        let (prefix, feature) = name
            .split_once('-')
            .filter(|(k, _)| matches!(*k, "min" | "max"))
            .unwrap_or(("", name.as_str()));
        let (actual, target) = match feature {
            "width" => (self.width, self.length(p)?),
            "height" => (self.height, self.length(p)?),
            "resolution" => {
                let Token::Dimension { value, unit, .. } = p.next()?.clone() else {
                    return Err(ParseError::unexpected_token());
                };
                (
                    self.dpr,
                    match unit.to_ascii_lowercase().as_str() {
                        "dppx" | "x" => value,
                        "dpi" => value / 96.,
                        "dpcm" => value * 2.54 / 96.,
                        _ => return Err(ParseError::unexpected_token()),
                    },
                )
            }
            _ => return Err(ParseError::unexpected_token()),
        };
        Ok(match prefix {
            "min" => actual >= target,
            "max" => actual <= target,
            _ => actual == target,
        })
    }
    // Unknown conditions stay invalid even when negated.
    fn condition(self, p: &mut Parser<'_>, allow_type: bool) -> Result<bool> {
        let negate = p.try_parse(|q| q.expect_ident_matching("not")).is_ok();
        let mut matched = if allow_type
            && (p.try_parse(|q| q.expect_ident_matching("screen")).is_ok()
                || p.try_parse(|q| q.expect_ident_matching("all")).is_ok())
        {
            true
        } else if allow_type && p.try_parse(|q| q.expect_ident_matching("print")).is_ok() {
            false
        } else {
            p.expect_parenthesis_block()?;
            p.parse_nested_block(|q| self.feature(q))?
        };
        while p.try_parse(|q| q.expect_ident_matching("and")).is_ok() {
            p.expect_parenthesis_block()?;
            matched &= p.parse_nested_block(|q| self.feature(q))?;
        }
        Ok(matched != negate)
    }
    pub fn matches(self, media: &str) -> bool {
        if media.trim().is_empty() {
            return true;
        }
        let mut parser = Parser::new(media);
        while !parser.is_exhausted() {
            if parser
                .parse_until_after(Delimiter::Comma, |p| self.condition(p, true))
                .unwrap_or(false)
            {
                return true;
            }
        }
        false
    }
    pub fn size(self, sizes: &str, auto: Option<f32>) -> f32 {
        let mut parser = Parser::new(sizes);
        while !parser.is_exhausted() {
            let result = parser.parse_until_after(Delimiter::Comma, |p| {
                if p.try_parse(|q| q.expect_ident_matching("auto")).is_ok() {
                    return Ok(auto.unwrap_or(self.width));
                }
                if let Ok(false) = p.try_parse(|q| self.condition(q, false)) {
                    return Err(ParseError::unexpected_token());
                }
                self.length(p)
            });
            if let Ok(size) = result {
                return size;
            }
        }
        self.width
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chromium_attribute_tables() {
        for (source, width) in [
            (include_str!("../../tests/upstream/sizes.json"), 500.),
            (include_str!("../../tests/upstream/fractional.json"), 500.5),
        ] {
            let media = Media {
                width,
                height: 600.,
                dpr: 2.,
            };
            let rows: Vec<(String, f32)> = serde_json::from_str(source).unwrap();
            assert_eq!(rows.len(), 53);
            for (sizes, expected) in rows {
                assert_eq!(media.size(&sizes, None), expected, "{sizes}");
            }
        }
    }
    #[test]
    fn chromium_math_table() {
        let media = Media {
            width: 500.,
            height: 643.,
            dpr: 2.,
        };
        let rows: Vec<(String, f32, bool, bool)> =
            serde_json::from_str(include_str!("../../tests/upstream/math.json")).unwrap();
        assert_eq!(rows.len(), 94);
        for (text, expected, valid, _) in rows {
            let actual = Parser::new(&text).parse_entirely(|p| media.length(p));
            assert_eq!(actual.is_ok(), valid, "{text}");
            if let Ok(value) = actual {
                assert!(
                    (value - expected).abs() <= expected.abs() * 1e-6,
                    "{text} {value} != {expected}"
                );
            }
        }
    }
}
