// CSSStyleSheetResource::CanUseSheet and same-origin font rule delivery.
// See upstream/NOTICES. Capture an existing style response only within
// its owning document. Never expose a response body or a redirect chain.
use super::*;
use cssparser::{Parser, Token};
use std::collections::BTreeMap;

pub(super) const ACCEPT: &str = "text/css,*/*;q=0.1";

pub(super) fn is_sheet(request: &Request) -> bool {
    request.headers.get("accept").is_some_and(|v| v == ACCEPT)
}

// The network layer handles HTTP(S) failures before the strict MIME test.
fn can_use_sheet(error: bool, lax: bool, mime: &str) -> bool {
    !error
        && (lax
            || mime.is_empty()
            || mime.eq_ignore_ascii_case("text/css")
            || mime.eq_ignore_ascii_case("application/x-unknown-content-type"))
}

pub(super) fn check(response: &ureq::http::Response<ureq::Body>) -> Result<(), String> {
    let mime = response
        .headers()
        .get("content-type")
        .map_or(Ok(""), |v| v.to_str())
        .map_err(|_| "invalid stylesheet type")?
        .split(';')
        .next()
        .unwrap_or("")
        .trim_ascii();
    can_use_sheet(!response.status().is_success(), false, mime)
        .then_some(())
        .ok_or_else(|| "stylesheet response rejected".into())
}

#[derive(Default)]
struct Cache {
    rules: BTreeMap<String, (String, String)>,
    changed: bool,
}

pub(crate) struct Sheets {
    origin: url::Origin,
    cache: Mutex<Cache>,
}

impl Sheets {
    pub(super) fn new(url: &Url) -> Self {
        Self {
            origin: url.origin(),
            cache: Mutex::default(),
        }
    }
    pub(super) fn accepts(&self, url: &Url) -> bool {
        matches!(url.scheme(), "http" | "https")
            && url.origin() == self.origin
            && url.as_str().len() <= 8192
    }
    pub(crate) fn changed(&self) -> bool {
        self.cache.lock().unwrap().changed
    }
    pub(crate) fn take(&self) -> Option<Value> {
        let mut cache = self.cache.lock().unwrap();
        std::mem::take(&mut cache.changed).then(|| serde_json::json!(cache.rules))
    }
    pub(super) fn store(
        &self,
        requested: &Url,
        resolved: &str,
        bytes: &[u8],
        charset: Option<&str>,
    ) {
        if !self.accepts(requested) || !Url::parse(resolved).is_ok_and(|url| self.accepts(&url)) {
            return;
        }
        let text = crate::blink::decoder::decode(bytes, "text/css", charset);
        let rules = font_rules(text.trim_start_matches('\u{feff}'));
        let mut cache = self.cache.lock().unwrap();
        let url = requested.as_str();
        if cache
            .rules
            .get(url)
            .is_some_and(|(base, css)| base == resolved && css == &rules)
        {
            return;
        }
        cache.changed |= cache.rules.remove(url).is_some();
        if !rules.is_empty()
            && cache.rules.len() < 64
            && cache.rules.values().map(|(_, s)| s.len()).sum::<usize>() + rules.len() <= 4_000_000
        {
            cache
                .rules
                .insert(url.to_owned(), (resolved.to_owned(), rules));
            cache.changed = true;
        }
    }
}

// Only pass top-level @font-face blocks to the worker. cssparser skips
// strings, comments and entire nested blocks, including their braces.
fn font_rules(css: &str) -> String {
    let mut p = Parser::new(css);
    let mut out = String::new();
    while let Ok(token) = p.next() {
        if matches!(token,Token::AtKeyword(s) if s.eq_ignore_ascii_case("font-face"))
            && p.try_parse(|p| p.expect_curly_bracket_block()).is_ok()
            && let Ok(body) = p.parse_nested_block::<_, _, ()>(|p| {
                let start = p.position();
                while p.next().is_ok() {}
                Ok(p.slice_from(start))
            })
        {
            out.push_str("@font-face{");
            out.push_str(body);
            out.push_str("}\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sheet_separates_origins_and_omits_unrelated_rules() {
        let page = Url::parse("https://example.test/").unwrap();
        let state = Sheets::new(&page);
        let request = page.join("css/site.css").unwrap();
        let css = br#"p{content:"@font-face{fake}"} /* @font-face{comment} */
            @media print{@font-face{nested}} @FONT-FACE {font-family:A;src:url("a}.woff2")}
            @font-face {font-family:B;src:url(b.woff2)}"#;
        state.store(&request, "https://other.test/site.css", css, None);
        assert!(state.take().is_none());
        state.store(&request, page.as_str(), css, None);
        let sent = state.take().unwrap();
        assert_eq!(
            sent[request.as_str()][1],
            "@font-face{font-family:A;src:url(\"a}.woff2\")}\n@font-face{font-family:B;src:url(b.woff2)}\n"
        );
        state.store(&request, page.as_str(), css, None);
        assert!(!state.changed());
        state.store(&request, page.as_str(), b"body{}", None);
        assert_eq!(state.take(), Some(serde_json::json!({})));
    }

    #[test]
    #[ignore = "requires upstream/compare-stylesheets.sh"]
    fn blink_sheet_mime() {
        let input =
            std::fs::read_to_string(std::env::var("BLINK_STYLESHEET_VECTORS").unwrap()).unwrap();
        assert_eq!(input.lines().count(), 8192);
        for row in input.lines() {
            let cols: Vec<_> = row.split('\t').collect();
            let flags = cols[0].parse::<u8>().unwrap();
            assert_eq!(
                can_use_sheet(flags & 1 != 0, flags & 2 != 0, cols[2]),
                cols[1] == "1",
                "{row}"
            );
        }
    }
}
