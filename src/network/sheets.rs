// CSSStyleSheetResource::CanUseSheet and same-origin font rule delivery.
// See upstream/NOTICES. Capture an existing style response only within
// its owning document. Never expose a response body or a redirect chain.
use super::*;
use crate::blink::supports::supports;
use blink_media::sheets::{self as css, Item, Library, Rule, Walk};
use blitz_dom::BaseDocument;
use std::cell::RefCell;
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
    rules: Library,
    sizes: BTreeMap<String, usize>,
    pending: BTreeMap<String, usize>,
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
    // StyleSheetContents::IsLoading checks descendants too. Keep an
    // unrelated print-only link from delaying a parser-blocking script.
    pub(crate) fn blocking(&self, doc: &BaseDocument) -> bool {
        let cache = self.cache.lock().unwrap();
        if cache.pending.is_empty() {
            return false;
        }
        let viewport = doc.viewport();
        let (width, height) = viewport.logical_size();
        let media = blink_media::Media {
            width,
            height,
            dpr: viewport.scale(),
        };
        let mut walk = Walk::new(&cache.rules, media);
        for id in doc.query_selector_all("link,style").unwrap_or_default() {
            let Some(node) = doc.get_node(id) else {
                continue;
            };
            let attr = |name: &str| node.attr(web_atoms::LocalName::from(name));
            if attr("disabled").is_some()
                || attr("media").is_some_and(|m| !m.is_empty() && !media.matches(m))
            {
                continue;
            }
            let mut pending = false;
            let mut check = |item: Item<'_>| {
                if let Item::Request(url) = item {
                    pending |= cache.pending.contains_key(url)
                }
            };
            if node
                .element_data()
                .is_some_and(|el| el.name.local == html5ever::local_name!("link"))
            {
                if attr("rel").is_some_and(|v| {
                    v.split_ascii_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("stylesheet"))
                }) && let Some(url) = attr("href").and_then(|s| doc.base_url().join(s).ok())
                {
                    walk.linked(url, &mut check);
                }
            } else {
                let text = node.text_content();
                if text.contains('@') {
                    walk.rules(doc.base_url(), &css::parse(&text, &supports), &mut check);
                }
            }
            if pending {
                return true;
            }
        }
        false
    }

    fn store(&self, key: &str, resolved: &str, rules: Vec<Rule>) {
        let mut cache = self.cache.lock().unwrap();
        if cache
            .rules
            .get(key)
            .is_some_and(|(base, old)| base == resolved && old == &rules)
        {
            return;
        }
        cache.changed |= cache.rules.remove(key).is_some();
        cache.sizes.remove(key);
        let size = serde_json::to_vec(&rules).unwrap().len();
        if !rules.is_empty()
            && cache.rules.len() < 64
            && cache.sizes.values().sum::<usize>() + size <= 4_000_000
        {
            cache.sizes.insert(key.into(), size);
            cache.rules.insert(key.into(), (resolved.into(), rules));
            cache.changed = true;
        }
    }
}

// Blitz discovers imports synchronously inside the response handler.
// Scope the parent chain to this callback. Every enqueued child owns its
// own copy, even when a different network thread ends up parsing it.
#[derive(Default)]
struct Parent {
    ancestors: Vec<String>,
    rebased: BTreeMap<String, Url>,
}
thread_local! {
    static PARENT:RefCell<Parent>=RefCell::default();
}

pub(super) struct Load {
    owner: Arc<Sheets>,
    key: String,
    parser_base: Url,
    parent: Parent,
}
impl Load {
    pub(super) fn accepts(&self, url: &Url) -> bool {
        self.owner.accepts(url)
    }
    pub(super) fn begin(owner: &Arc<Sheets>, url: &mut Url) -> Option<Box<Self>> {
        let parser_base = url.clone();
        let mut parent = Parent::default();
        PARENT.with_borrow(|current| {
            parent.ancestors = current.ancestors.clone();
            if let Some(actual) = current.rebased.get(&css::key(parser_base.clone())) {
                *url = actual.clone()
            }
        });
        let key = css::key(url.clone());
        if parent.ancestors.contains(&key) || parent.ancestors.len() > 2 * css::MAX_DEPTH {
            return None;
        }
        parent.ancestors.push(key.clone());
        *owner
            .cache
            .lock()
            .unwrap()
            .pending
            .entry(key.clone())
            .or_default() += 1;
        Some(Box::new(Self {
            owner: owner.clone(),
            key,
            parser_base,
            parent,
        }))
    }
    pub(super) fn store(&mut self, resolved: &str, bytes: &[u8], charset: Option<&str>) {
        let Ok(base) = Url::parse(resolved) else {
            return;
        };
        if !self.owner.accepts(&base) {
            return;
        }
        let text = crate::blink::decoder::decode(bytes, "text/css", charset);
        let rules = css::parse(&text, &supports);
        // The renderer resolves imports using the original request URL.
        // Blink uses the final response URL, including redirected parents.
        if self.parser_base != base {
            for rule in &rules {
                if let Rule::Import(href, _) = rule
                    && let (Ok(from), Ok(to)) = (self.parser_base.join(href), base.join(href))
                {
                    self.parent.rebased.insert(css::key(from), to);
                }
            }
        }
        self.parent.ancestors.push(css::key(base));
        self.owner.store(&self.key, resolved, rules);
    }
    pub(super) fn deliver(&mut self, apply: impl FnOnce()) {
        let previous = PARENT.replace(std::mem::take(&mut self.parent));
        apply();
        PARENT.replace(previous);
    }
}
impl Drop for Load {
    fn drop(&mut self) {
        let mut cache = self.owner.cache.lock().unwrap();
        if let Some(n) = cache.pending.get_mut(&self.key) {
            *n -= 1;
            if *n == 0 {
                cache.pending.remove(&self.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sheet_separates_origins_and_omits_unrelated_rules() {
        let page = Url::parse("https://example.test/").unwrap();
        let state = Arc::new(Sheets::new(&page));
        let request = page.join("css/site.css").unwrap();
        let css = br#"p{content:"@font-face{fake}"} /* @font-face{comment} */
            @media print{@font-face{nested}} @FONT-FACE {font-family:A;src:url("a}.woff2")}
            @font-face {font-family:B;src:url(b.woff2)}"#;
        let mut load = Load::begin(&state, &mut request.clone()).unwrap();
        load.store("https://other.test/site.css", css, None);
        assert!(state.take().is_none());
        load.store(page.as_str(), css, None);
        let sent = state.take().unwrap();
        let data = sent[request.as_str()][1].to_string();
        assert!(
            data.contains("font-family:A")
                && data.contains("font-family:B")
                && data.contains("nested")
        );
        assert!(!data.contains("fake") && !data.contains("comment"));
        load.store(page.as_str(), css, None);
        assert!(!state.changed());
        load.store(page.as_str(), b"body{}", None);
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
