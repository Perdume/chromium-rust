// CSSSupportsParser, DOMWindowCSS::supports and CSSParser::ParseSupportsCondition.
// See upstream/NOTICES. Delegate feature grammars to the Rust style engine.
use blink_media::sheets::Condition;
use cssparser::{ParseError, Parser, Token};
use std::sync::LazyLock;
use style::{
    context::QuirksMode,
    parser::ParserContext,
    properties::{PropertyDeclaration, PropertyId, SourcePropertyDeclaration},
    stylesheets::{
        CssRuleType, Origin, UrlExtraData,
        supports_rule::{Declaration, RawSelector},
    },
};
use style_traits::ParsingMode;

type Parsed = Result<bool, ParseError<()>>;

fn context() -> ParserContext<'static> {
    static BASE: LazyLock<UrlExtraData> =
        LazyLock::new(|| UrlExtraData::from(url::Url::parse("about:blank").unwrap()));
    ParserContext::new(
        Origin::Author,
        &BASE,
        Some(CssRuleType::Style),
        ParsingMode::DEFAULT,
        QuirksMode::NoQuirks,
        Default::default(),
        None,
        None,
        Default::default(),
    )
}

// Validate <any-value> before applying "not". A malformed token must not
// accidentally turn an invalid condition into a supported one. Bound depth
// before entering recursive property and selector parsers too.
fn validate(p: &mut Parser, depth: usize) -> Result<(), ParseError<()>> {
    if depth > 32 {
        return Err(ParseError::custom(()));
    }
    while let Ok(token) = p.next() {
        match token {
            Token::ParenthesisBlock
            | Token::CurlyBracketBlock
            | Token::SquareBracketBlock
            | Token::Function(_) => p.parse_nested_block(|q| validate(q, depth + 1))?,
            t if t.is_parse_error() => return Err(ParseError::custom(())),
            _ => {}
        }
    }
    Ok(())
}

fn valid(text: &str) -> bool {
    text.len() <= 65536 && validate(&mut Parser::new(text), 0).is_ok()
}

fn property(name: &str, value: &str) -> bool {
    let mut cx = context();
    let Ok(id) = PropertyId::parse(name, &cx) else {
        return false;
    };
    // Unlike a complete declaration, this overload takes a value only.
    let mut out = SourcePropertyDeclaration::default();
    Parser::new(value)
        .parse_entirely(|p| PropertyDeclaration::parse_into(&mut out, id, &mut cx, p))
        .is_ok()
}

fn declaration_or_condition(p: &mut Parser) -> Parsed {
    if let Ok(decl) = p.try_parse(Declaration::parse) {
        return Ok(decl.eval(&mut context()));
    }
    condition(p)
}

// CSSSupportsParser::ConsumeSupportsInParens. Unknown balanced features
// are <general-enclosed> and evaluate to false.
fn operand(p: &mut Parser) -> Parsed {
    match p.next()?.clone() {
        Token::ParenthesisBlock => p.parse_nested_block(|q| {
            if let Ok(v) = q.try_parse(|r| r.parse_entirely(declaration_or_condition)) {
                return Ok(v);
            }
            while q.next().is_ok() {}
            Ok(false)
        }),
        Token::Function(name) => p.parse_nested_block(|q| {
            let start = q.position();
            let keyword = q
                .try_parse(|r| {
                    r.parse_entirely(|t| -> Result<_, ParseError<()>> {
                        Ok(t.expect_ident_cloned()?.to_ascii_lowercase())
                    })
                })
                .ok();
            while q.next().is_ok() {}
            let supported = match name.to_ascii_lowercase().as_str() {
                "selector" => RawSelector(q.slice_from(start).into()).eval(&context()),
                "font-format" => matches!(
                    keyword.as_deref(),
                    Some("woff" | "woff2" | "opentype" | "truetype")
                ),
                "font-tech" => {
                    matches!(keyword.as_deref(), Some("features-opentype" | "variations"))
                }
                _ => false,
            };
            Ok(supported)
        }),
        _ => Err(ParseError::custom(())),
    }
}

// Consume every operand even after a decisive true/false. In Blink both
// operators propagate kParseFailure, represented here by Err.
fn condition(p: &mut Parser) -> Parsed {
    if p.try_parse(|q| q.expect_ident_matching("not")).is_ok() {
        return Ok(!operand(p)?);
    }
    let mut result = operand(p)?;
    if p.is_exhausted() {
        return Ok(result);
    }
    let op = p.expect_ident_cloned()?;
    let and = op.eq_ignore_ascii_case("and");
    if !and && !op.eq_ignore_ascii_case("or") {
        return Err(ParseError::custom(()));
    }
    loop {
        let next = operand(p)?;
        result = if and { result && next } else { result || next };
        if p.is_exhausted() {
            break;
        }
        p.expect_ident_matching(&op)?;
    }
    Ok(result)
}

pub fn supports(kind: Condition, text: &str) -> bool {
    if !valid(text) {
        return false;
    }
    let mut p = Parser::new(text);
    match kind {
        Condition::Rule => p.parse_entirely(condition),
        Condition::Import | Condition::Window => p.parse_entirely(declaration_or_condition),
    }
    .unwrap_or(false)
}

pub fn query(data: &serde_json::Value) -> bool {
    let Some(text) = data["text"].as_str() else {
        return false;
    };
    if let Some(name) = data["property"].as_str() {
        return name.len() <= 65536 && valid(text) && property(name, text);
    }
    serde_json::from_value(data["kind"].clone()).is_ok_and(|kind| supports(kind, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rule_declaration_and_limits() {
        assert!(!supports(Condition::Rule, "display: grid"));
        assert!(supports(Condition::Import, "display:grid"));
        assert!(supports(Condition::Window, "display: grid"));
        assert!(supports(
            Condition::Rule,
            "(display:grid)and/**/(width:1px)"
        ));
        assert!(!supports(Condition::Rule, "(display:grid) or invalid"));
        assert!(!supports(Condition::Rule, "not (color:red])"));
        assert!(!supports(Condition::Rule, &"(".repeat(1_000)));
        assert!(!supports(Condition::Window, &"a".repeat(65537)));
        assert!(!property("width", "5"));
        assert!(property("width", "5%"));
    }
    #[test]
    #[ignore = "requires upstream/compare-supports.sh"]
    fn blink_conditions() {
        let rows =
            std::fs::read_to_string(std::env::var("BLINK_SUPPORTS_VECTORS").unwrap()).unwrap();
        let mut count = 0;
        for line in rows.lines() {
            let (mode, text) = line.split_once(' ').unwrap();
            let kind = if mode.starts_with('w') {
                Condition::Window
            } else {
                Condition::Rule
            };
            assert_eq!(supports(kind, text), mode.ends_with('1'), "{kind:?} {text}");
            count += 1;
        }
        assert!(count > 4096);
        println!("Blink matched {count} supports queries");
    }
}
