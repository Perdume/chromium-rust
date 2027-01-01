// RuleSet::AddRulesFromSheet and StyleRuleImport::RequestStyleSheet.
// Shared by the resource loader and FontFaceSet. See upstream/NOTICES.
use super::Media;
use cssparser::{
    AtRuleParser, CowRcStr, ParseError, Parser, ParserState, QualifiedRuleParser, StyleSheetParser,
};
use std::collections::BTreeMap;
use url::Url;

pub const MAX_DEPTH: usize = 16;
pub type Library = BTreeMap<String, (String, Vec<Rule>)>;

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Rule {
    Import(String, String),
    Face(String),
    Group(String, Vec<Rule>),
}
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum Condition {
    Rule,
    Import,
    Window,
}
type Evaluate<'a> = &'a dyn Fn(Condition, &str) -> bool;

struct Filter<'a> {
    evaluate: Evaluate<'a>,
    imports: bool,
    depth: usize,
}

fn remaining(p: &mut Parser) -> String {
    let start = p.position();
    while p.next().is_ok() {}
    p.slice_from(start).trim().to_owned()
}

impl<'i> QualifiedRuleParser<'i> for Filter<'_> {
    type Prelude = ();
    type QualifiedRule = Rule;
    type Error = ();
    fn parse_prelude(&mut self, _: &mut Parser<'i>) -> Result<(), ParseError<()>> {
        self.imports = false;
        Err(ParseError::custom(()))
    }
}

impl<'i> AtRuleParser<'i> for Filter<'_> {
    type Prelude = Rule;
    type AtRule = Rule;
    type Error = ();
    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        p: &mut Parser<'i>,
    ) -> Result<Rule, ParseError<()>> {
        if self.imports && name.eq_ignore_ascii_case("import") {
            let href = p.expect_url_or_string()?.to_string();
            if p.try_parse(|p| p.expect_ident_matching("layer")).is_err()
                && p.try_parse(|p| p.expect_function_matching("layer")).is_ok()
            {
                p.parse_nested_block(|p| {
                    p.expect_ident()?;
                    while !p.is_exhausted() {
                        p.expect_delim('.')?;
                        p.expect_ident()?;
                    }
                    Ok(())
                })?;
            }
            if p.try_parse(|p| p.expect_function_matching("supports"))
                .is_ok()
                && !p
                    .parse_nested_block(|q| Ok((self.evaluate)(Condition::Import, &remaining(q))))?
            {
                return Err(ParseError::custom(()));
            }
            return Ok(Rule::Import(href, remaining(p)));
        }
        if name.eq_ignore_ascii_case("layer") {
            remaining(p);
            return Ok(Rule::Group(String::new(), vec![]));
        }
        self.imports = false;
        if name.eq_ignore_ascii_case("supports") {
            return if (self.evaluate)(Condition::Rule, &remaining(p)) {
                Ok(Rule::Group(String::new(), vec![]))
            } else {
                Err(ParseError::custom(()))
            };
        }
        if name.eq_ignore_ascii_case("media") {
            return Ok(Rule::Group(remaining(p), vec![]));
        }
        if name.eq_ignore_ascii_case("font-face") && p.is_exhausted() {
            return Ok(Rule::Face(String::new()));
        }
        Err(ParseError::custom(()))
    }
    fn rule_without_block(&mut self, rule: Rule, _: &ParserState) -> Result<Rule, ()> {
        if matches!(rule, Rule::Import(..)) {
            Ok(rule)
        } else {
            Err(())
        }
    }
    fn parse_block(
        &mut self,
        rule: Rule,
        _: &ParserState,
        p: &mut Parser<'i>,
    ) -> Result<Rule, ParseError<()>> {
        self.imports = false;
        match rule {
            Rule::Face(_) => Ok(Rule::Face(remaining(p))),
            Rule::Group(query, _) if self.depth < MAX_DEPTH => {
                let children = collect(p, self.depth + 1, self.evaluate);
                if children.is_empty() {
                    return Err(ParseError::custom(()));
                }
                Ok(Rule::Group(query, children))
            }
            _ => Err(ParseError::custom(())),
        }
    }
}
fn collect(p: &mut Parser, depth: usize, evaluate: Evaluate<'_>) -> Vec<Rule> {
    let mut filter = Filter {
        evaluate,
        imports: depth == 0,
        depth,
    };
    StyleSheetParser::new(p, &mut filter)
        .flatten()
        .take(4096)
        .collect()
}
pub fn parse(css: &str, evaluate: Evaluate<'_>) -> Vec<Rule> {
    if !css.contains('@') {
        return vec![];
    }
    collect(
        &mut Parser::new(css.trim_start_matches('\u{feff}')),
        0,
        evaluate,
    )
}

pub fn key(mut url: Url) -> String {
    url.set_fragment(None);
    url.into()
}

// The path through the active imports, not a global visited set, limits
// recursion. Two siblings can legally reference the same file.
pub struct Walk<'a> {
    library: &'a Library,
    screen: Media,
    stack: Vec<(String, String)>,
    path: Vec<usize>,
    left: usize,
    bytes: usize,
}
pub enum Item<'a> {
    Request(&'a str),
    Face(&'a [usize], &'a Url, &'a str),
}
impl<'a> Walk<'a> {
    pub fn new(library: &'a Library, screen: Media) -> Self {
        Self {
            library,
            screen,
            stack: vec![],
            path: vec![],
            left: 8192,
            bytes: 4_000_000,
        }
    }
    pub fn linked(&mut self, request: Url, visit: &mut impl FnMut(Item<'_>)) {
        if self.left == 0 || self.stack.len() > MAX_DEPTH {
            return;
        }
        let name = key(request);
        if self.stack.iter().any(|(a, b)| a == &name || b == &name) {
            return;
        }
        visit(Item::Request(&name));
        let Some((resolved, rules)) = self.library.get(&name) else {
            return;
        };
        let Ok(base) = Url::parse(resolved) else {
            return;
        };
        self.stack.push((name, key(base.clone())));
        self.rules(&base, rules, visit);
        self.stack.pop();
    }
    pub fn rules(&mut self, base: &Url, rules: &[Rule], visit: &mut impl FnMut(Item<'_>)) {
        for (index, rule) in rules.iter().enumerate() {
            if self.left == 0 {
                break;
            }
            self.left -= 1;
            self.path.push(index);
            match rule {
                Rule::Import(href, media)
                    if (media.is_empty() || self.screen.matches(media))
                        && let Ok(url) = base.join(href) =>
                {
                    self.linked(url, visit);
                }
                Rule::Group(media, children) if media.is_empty() || self.screen.matches(media) => {
                    self.rules(base, children, visit);
                }
                Rule::Face(body) if body.len() <= self.bytes => {
                    self.bytes -= body.len();
                    visit(Item::Face(&self.path, base, body));
                }
                _ => {}
            }
            self.path.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(library: &Library, width: f32) -> Vec<String> {
        let mut out = vec![];
        let mut walk = Walk::new(
            library,
            Media {
                width,
                height: 600.,
                dpr: 1.,
            },
        );
        walk.linked(Url::parse("https://example.test/0").unwrap(), &mut |item| {
            if let Item::Face(_, _, body) = item {
                out.push(body.to_owned())
            }
        });
        out
    }
    #[test]
    fn media_layers_depth_first_and_cycles() {
        let mut sheets = Library::new();
        for (i, css) in [
            r#"@layer reset, content;
                @import url(1) layer(content) (min-width:600px);
                @import "2";
                @media screen {@media (max-width:500px){@font-face{small}}}
                @font-face{main}
                @import "2";"#,
            r#"@import "0#fragment"; @layer { @font-face{layer} }"#,
            r#"@import "1"; @font-face{second}"#,
        ]
        .iter()
        .enumerate()
        {
            let url = format!("https://example.test/{i}");
            sheets.insert(url.clone(), (url, parse(css, &|_, _| false)));
        }
        assert_eq!(order(&sheets, 800.), ["layer", "layer", "second", "main"]);
        assert_eq!(order(&sheets, 400.), ["layer", "second", "small", "main"]);
    }
    #[test]
    #[ignore = "requires upstream/compare-imports.sh"]
    fn blink_import_order() {
        let rows = std::fs::read_to_string(std::env::var("BLINK_IMPORT_VECTORS").unwrap()).unwrap();
        assert_eq!(rows.lines().count(), 1024);
        for row in rows.lines() {
            use std::fmt::Write;
            let mut fields = row.split_ascii_whitespace();
            let mut sheets = Library::new();
            let mut css = vec![String::new(); 32];
            for i in 1..32 {
                let parent = fields.next().unwrap().parse::<usize>().unwrap();
                let flags = fields.next().unwrap().parse::<u8>().unwrap();
                let target = if flags & 8 != 0 { 99 } else { i };
                let layer = if flags & 4 != 0 { "layer(x)" } else { "" };
                let support = if flags & 1 != 0 {
                    "supports(unsupported: value)"
                } else {
                    ""
                };
                let media = if flags & 2 != 0 { "print" } else { "screen" };
                writeln!(
                    &mut css[parent],
                    "@import url({target}) {layer} {support} {media};"
                )
                .unwrap();
            }
            for (i, mut text) in css.into_iter().enumerate() {
                let url = format!("https://example.test/{i}");
                write!(&mut text, "@font-face{{{i}}}").unwrap();
                sheets.insert(url.clone(), (url, parse(&text, &|_, _| false)));
            }
            assert_eq!(order(&sheets, 800.), fields.collect::<Vec<_>>());
        }
    }
}
