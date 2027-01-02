// Parser-inserted classics and modules. Rust port of ScriptLoader's preparation
// and scheduling decisions and AllowedByNosniff. See upstream/NOTICES.
use crate::network::{LoadedScript, Resources, ScriptKind, ScriptRequest, ScriptSource};
use blitz_dom::BaseDocument;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, TryRecvError},
};
use url::Url;
use web_atoms::LocalName;

#[path = "base.rs"]
mod base;
#[path = "classic.rs"]
mod classic;
use super::tree;
use blitz_dom::NodeId;
use classic::{classic, javascript, supported_event};
use std::sync::Arc;

pub fn allowed_response(mime: &str, nosniff: bool) -> bool {
    if javascript(mime) {
        return true;
    }
    !nosniff
        && !["image/", "audio/", "video/", "text/csv"]
            .iter()
            .any(|prefix| {
                mime.get(..prefix.len())
                    .is_some_and(|s| s.eq_ignore_ascii_case(prefix))
            })
}

// ModuleScriptFetcher::WasModuleLoadSuccessful and IsJSONMimeType.
pub fn module_mime(mime: &str, json: bool) -> bool {
    if !json {
        return javascript(mime);
    }
    let mime = mime.to_ascii_lowercase();
    let token = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
    };
    matches!(mime.as_str(), "application/json" | "text/json")
        || mime
            .split_once('/')
            .is_some_and(|(a, b)| token(a) && token(b) && b.ends_with("+json"))
}

fn resolve(origin: &Url, base: &Url, src: &str) -> Option<Url> {
    let src = src.trim_matches([' ', '\n', '\r', '\t', '\x0c']);
    if src.is_empty() {
        return None;
    }
    if src.len() > 8192 {
        return None;
    }
    let url = base.join(src).ok()?;
    crate::network::resolve(origin, url.as_str(), true).filter(|u| u.as_str().len() <= 8192)
}

enum Script {
    Phase(&'static str),
    Ready(NodeId, String),
    Entry(Value),
    Pending(NodeId, Receiver<Option<LoadedScript>>),
}
impl Script {
    fn ready(&mut self, sources: &mut Vec<ScriptSource>) -> bool {
        if let Self::Pending(id, rx) = self {
            let mut entry = match rx.try_recv() {
                Ok(Some(loaded)) => loaded.frame(sources),
                Ok(None) | Err(TryRecvError::Disconnected) => json!({}),
                Err(TryRecvError::Empty) => return false,
            };
            entry["at"] = json!(id.as_u64());
            entry["external"] = json!(true);
            *self = Self::Entry(entry);
        }
        true
    }
}

#[derive(Default)]
pub struct Queue {
    pub(crate) policy: crate::network::Policy,
    ordered: VecDeque<Script>,
    asynchronous: Vec<Script>,
    deferred: VecDeque<Script>,
    loading: bool,
    pub(crate) quirks: bool,
    parser: Option<Box<tree::Stream>>,
    origin: Option<Url>,
    resources: Option<Arc<Resources>>,
    remaining: u8,
    modules_left: u8,
    pub(crate) sources: Vec<ScriptSource>,
    fetches_left: u8,
    script_urls: std::collections::HashMap<NodeId, Url>,
    inline_lines: std::collections::HashMap<NodeId, u64>,
}

fn connected(doc: &BaseDocument, id: NodeId) -> bool {
    let Some(mut ancestor) = doc.get_node(id) else {
        return false;
    };
    while let Some(parent) = ancestor.parent.and_then(|p| doc.get_node(p)) {
        ancestor = parent;
    }
    ancestor.id == doc.root_node().id
}
impl Queue {
    pub fn new(doc: &BaseDocument, source: &str, url: &str, resources: Arc<Resources>) -> Self {
        Self {
            parser: Some(Box::new(tree::Stream::new(doc, source))),
            origin: Url::parse(url).ok(),
            resources: Some(resources),
            remaining: 16,
            modules_left: 32,
            fetches_left: 128,
            ..Self::default()
        }
    }
    pub fn window_fetch(
        &mut self,
        request: &Value,
        inflight: usize,
    ) -> Option<crate::network::FetchHandle> {
        self.fetches_left = self.fetches_left.checked_sub(1)?;
        let input = crate::network::Fetch::parse(self.origin.as_ref()?, request, self.policy)?;
        self.resources.as_ref()?.window_fetch(input, inflight)
    }
    // Check every worker request against the original page, never an
    // origin supplied by JS, a <base> element or a previous response.
    pub fn fetch_module(&mut self, request: &Value) -> Option<Receiver<Option<LoadedScript>>> {
        let integrity = request["integrity"].as_str().unwrap_or_default().to_owned();
        let raw = request["url"].as_str()?;
        if raw.len() > 8192
            || integrity.len() > 8192
            || !crate::blink::integrity::supported(&integrity)
        {
            return None;
        }
        let origin = self.origin.as_ref()?;
        let (url, kind) = match request["kind"].as_str()? {
            "classic" => {
                let url = resolve(origin, origin, Url::parse(raw).ok()?.as_str())?;
                let cors = request["cors"]
                    .as_bool()?
                    .then_some(request["include"].as_bool()?);
                let transport = ScriptRequest::classic(
                    origin,
                    &url,
                    cors,
                    request["policy"].as_str(),
                    self.policy,
                    &integrity,
                )?;
                self.remaining = self.remaining.checked_sub(1)?;
                (
                    url,
                    ScriptKind::Classic {
                        request: Box::new(transport),
                        charset: request["charset"].as_str().map(str::to_owned),
                        integrity,
                    },
                )
            }
            kind @ ("js" | "json") => {
                let (url, request) =
                    ScriptRequest::module(origin, raw, request, self.policy, &self.sources)?;
                self.modules_left = self.modules_left.checked_sub(1)?;
                (
                    url,
                    ScriptKind::Module {
                        json: kind == "json",
                        integrity,
                        request: Box::new(request),
                    },
                )
            }
            _ => return None,
        };
        Some(self.resources.as_ref()?.script(url, kind))
    }
    pub fn base(&self, doc: &BaseDocument) -> Url {
        let origin = self.origin.as_ref().unwrap_or_else(|| doc.base_url());
        doc.query_selector("base[href]")
            .ok()
            .flatten()
            .and_then(|id| {
                doc.get_node(id)?
                    .element_data()?
                    .attr(LocalName::from("href"))
            })
            .and_then(|href| base::resolve(origin, href))
            .unwrap_or_else(|| origin.clone())
    }
    pub fn script_line(&self, id: NodeId) -> Option<u64> {
        self.inline_lines.get(&id).copied()
    }
    pub fn script_url(&self, id: NodeId) -> Option<&Url> {
        self.script_urls.get(&id)
    }
    pub(crate) fn sheets(&self) -> Option<&crate::network::Sheets> {
        self.resources.as_ref()?.sheets.as_deref()
    }
    pub(crate) fn load_pending(&self) -> bool {
        self.loading
    }

    pub fn can_advance(&self) -> bool {
        self.parser.is_some() && self.ordered.is_empty()
    }
    pub fn disable(&mut self) {
        self.resources = None;
        self.loading = false;
        self.ordered.clear();
        self.asynchronous.clear();
        self.deferred.clear();
    }

    pub fn advance(
        &mut self,
        doc: &mut BaseDocument,
        doctype: &mut Option<String>,
        order: &mut std::collections::HashMap<NodeId, usize>,
    ) -> bool {
        if !self.can_advance() {
            return false;
        }
        let parser = self.parser.as_mut().unwrap();
        let script = parser.advance(doc, doctype, order);
        self.quirks = parser.quirks();
        // Process newly inserted, connected HTML meta elements in parser order
        // before the next script runs. Template contents are detached.
        for id in parser.meta.drain(..) {
            if connected(doc, id)
                && let Some(el) = doc.get_node(id).and_then(|n| n.element_data())
                && el
                    .attr(LocalName::from("name"))
                    .is_some_and(|s| s.eq_ignore_ascii_case("referrer"))
                && let Some(policy) = el
                    .attr(LocalName::from("content"))
                    .and_then(crate::network::Policy::meta)
            {
                self.policy = policy;
            }
        }
        if let Some((id, line)) = script {
            if self.resources.is_some() {
                self.prepare(doc, id, line);
            }
        } else {
            self.parser = None;
            // A scriptless document can still need declarative shadow trees
            // or the Rust font decoder.
            if !self.loading && self.resources.is_some() {
                self.loading = doc
                    .query_selector("template[shadowrootmode]")
                    .ok()
                    .flatten()
                    .is_some()
                    || doc
                        .query_selector_all("style")
                        .unwrap_or_default()
                        .into_iter()
                        .filter_map(|id| doc.get_node(id))
                        .any(|style| {
                            style
                                .text_content()
                                .as_bytes()
                                .windows(10)
                                .any(|word| word.eq_ignore_ascii_case(b"@font-face"))
                        });
            }
            if self.loading {
                // PrepareToStopParsing precedes deferred classics and FinishedParsing.
                self.ordered.push_back(Script::Phase("interactive"));
                self.ordered.append(&mut self.deferred);
                self.ordered.push_back(Script::Phase("DOMContentLoaded"));
            }
        }
        true
    }
    fn prepare(&mut self, doc: &BaseDocument, id: NodeId, line: u64) {
        let Some(node) = doc.get_node(id) else { return };
        if !connected(doc, id) {
            return;
        }
        let Some(el) = node.element_data() else {
            return;
        };
        let attr = |name: &str| el.attr(LocalName::from(name));
        if attr("type").is_some_and(|s| s.eq_ignore_ascii_case("importmap")) {
            let mut entry = json!({"at":id.as_u64(),"importmap":true});
            if attr("src").is_none() {
                let source = node.text_content();
                if source.is_empty() {
                    return;
                }
                entry["code"] = source.into();
                entry["base"] = self.base(doc).as_str().into();
            }
            self.loading = true;
            self.ordered.push_back(Script::Entry(entry));
            return;
        }
        if attr("type").is_some_and(|s| s.eq_ignore_ascii_case("module")) {
            let base = self.base(doc);
            let mut entry = if let Some(src) = attr("src") {
                let allowed = attr("integrity").is_none_or(crate::blink::integrity::supported)
                    && !src.trim_ascii().is_empty();
                let url = allowed.then(|| base.join(src).ok()).flatten();
                json!({"at":id.as_u64(),"module":true,"external":true,"integrity":attr("integrity"),"url":url.as_ref().map(Url::as_str)})
            } else {
                let source = node.text_content();
                if source.is_empty() {
                    return;
                }
                // Resolve static specifiers when preparing the script, before
                // a subsequent import map can change their interpretation.
                self.ordered.push_back(Script::Entry(json!({
                    "prepareInline":id.as_u64(),"line":line,"code":source,"base":base.as_str()
                })));
                json!({"at":id.as_u64(),"module":true,"inline":id.as_u64(),"base":base.as_str()})
            };
            self.loading = true;
            entry["crossorigin"] = json!(attr("crossorigin"));
            entry["referrerpolicy"] = json!(attr("referrerpolicy"));
            let module = Script::Entry(entry);
            if attr("async").is_some() {
                self.asynchronous.push(module)
            } else {
                self.deferred.push_back(module)
            }
            return;
        }
        if !classic(attr("type"), attr("language"))
            || attr("nomodule").is_some()
            || !supported_event(attr("for"), attr("event"))
        {
            return;
        }
        let Some(src) = attr("src") else {
            let source = node.text_content();
            if !source.is_empty() {
                self.loading = true;
                self.inline_lines.insert(id, line);
                self.ordered.push_back(Script::Ready(id, source))
            }
            return;
        };
        let integrity = attr("integrity").unwrap_or_default();
        let prepare = || {
            if self.remaining == 0
                || integrity.len() > 8192
                || !crate::blink::integrity::supported(integrity)
            {
                return None;
            }
            let origin = self.origin.as_ref()?;
            let url = resolve(origin, &self.base(doc), src)?;
            let cors = attr("crossorigin").map(|v| v.eq_ignore_ascii_case("use-credentials"));
            let request = ScriptRequest::classic(
                origin,
                &url,
                cors,
                attr("referrerpolicy"),
                self.policy,
                integrity,
            )?;
            Some((url, request))
        };
        let Some((url, request)) = prepare() else {
            self.loading = true;
            self.ordered
                .push_back(Script::Entry(json!({"at":id.as_u64(),"external":true})));
            return;
        };
        self.script_urls.insert(id, url.clone());
        self.remaining -= 1;
        self.loading = true;
        let pending = Script::Pending(
            id,
            self.resources.as_ref().unwrap().script(
                url,
                ScriptKind::Classic {
                    request: Box::new(request),
                    charset: attr("charset").map(str::to_owned),
                    integrity: integrity.to_owned(),
                },
            ),
        );
        if attr("async").is_some() {
            self.asynchronous.push(pending)
        } else if attr("defer").is_some() {
            self.deferred.push_back(pending)
        } else {
            self.ordered.push_back(pending)
        }
    }
    pub fn drain_ready(&mut self, images_ready: bool, styles_ready: bool) -> Vec<Value> {
        let mut batch = Vec::new();
        // HTMLParserScriptRunner checks IsScriptExecutionReady before
        // running parser-blocking scripts. Async scripts stay independent.
        while styles_ready
            && self
                .ordered
                .front_mut()
                .is_some_and(|s| s.ready(&mut self.sources))
        {
            match self.ordered.pop_front() {
                Some(Script::Ready(id, code)) if !code.is_empty() => {
                    batch.push(json!({"at":id.as_u64(),"code":code}))
                }
                Some(Script::Entry(entry)) => batch.push(entry),
                Some(Script::Phase(event)) => batch.push(json!({"phase":event})),
                _ => {}
            }
        }
        self.asynchronous.retain_mut(|script| {
            if !script.ready(&mut self.sources) {
                return true;
            }
            if let Script::Entry(entry) = script {
                batch.push(entry.take());
            }
            if let Script::Ready(id, code) = script
                && !code.is_empty()
            {
                batch.push(json!({"at":id.as_u64(),"code":code}));
            }
            false
        });
        if self.loading
            && self.parser.is_none()
            && images_ready
            && styles_ready
            && self.asynchronous.is_empty()
            && self.ordered.is_empty()
        {
            batch.push(json!({"phase":"complete"}));
            self.loading = false;
        }
        batch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    #[test]
    fn prepare_classic() {
        assert!(classic(None, None));
        assert!(classic(Some(""), Some("vbscript")));
        assert!(!classic(None, Some("vbscript")));
        assert!(classic(None, Some("JavaScript1.5")));
        assert!(classic(Some(" TEXT/LIVESCRIPT "), None));
        for typ in [
            " ",
            "module",
            "importmap",
            "application/json",
            "text/javascript;charset=utf-8",
            "text/javascript1.6",
        ] {
            assert!(!classic(Some(typ), None));
        }
        assert!(supported_event(Some(" Window "), Some("OnLoad()")));
        assert!(!supported_event(Some("document"), Some("onclick")));
    }
    #[test]
    fn allowed_script_response() {
        assert!(allowed_response("application/x-javascript", true));
        assert!(!allowed_response("text/plain", true));
        assert!(allowed_response("text/plain", false));
        for mime in ["image/png", "Audio/Ogg", "video/mp4", "text/csv"] {
            assert!(!allowed_response(mime, false));
        }
    }
    #[test]
    fn module_types_are_strict() {
        for mime in ["text/javascript", "Application/EcmaScript"] {
            assert!(module_mime(mime, false));
            assert!(!module_mime(mime, true));
        }
        for mime in ["application/json", "text/json", "Application/ld+JSON"] {
            assert!(module_mime(mime, true));
            assert!(!module_mime(mime, false));
        }
        for invalid in [
            "",
            "text/plain",
            "application/xml",
            "foo+json",
            "a/b/c+json",
            "bad type/data+json",
        ] {
            assert!(!module_mime(invalid, true));
            assert!(!module_mime(invalid, false));
        }
    }
    #[test]
    fn worker_cannot_supply_a_different_origin() {
        let mut q = Queue {
            origin: Url::parse("https://example.org/app/").ok(),
            resources: Some(crate::network::Client::new().resources()),
            modules_left: 2,
            ..Default::default()
        };
        for url in [
            "file:///local.js",
            "/no-base",
            "http://example.org/x",
            "https://example.org:8000/x",
            "https://other.org/",
            "https://name@example.org/x",
        ] {
            assert!(q.fetch_module(&json!({"url":url,"kind":"js"})).is_none());
        }
        assert_eq!(q.modules_left, 2);
        assert_eq!(
            q.resources
                .unwrap()
                .tracker
                .pending
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );
    }
    #[test]
    fn restrict_external_origin() {
        let doc = Url::parse("https://example.org/a/").unwrap();
        assert_eq!(
            resolve(&doc, &doc, " b.js ").unwrap().as_str(),
            "https://example.org/a/b.js"
        );
        for bad in [
            " ",
            "//other.org/script",
            "data:text/javascript,1",
            "http://example.org/",
            "https://user@example.org/",
        ] {
            assert!(resolve(&doc, &doc, bad).is_none());
        }
    }
    #[test]
    fn blocking_stylesheets_hold_classic_but_not_async_scripts() {
        let id = NodeId::from_u64(7);
        let mut q = Queue {
            ordered: VecDeque::from([Script::Ready(id, "ordered".into())]),
            asynchronous: vec![Script::Ready(id, "async".into())],
            ..Queue::default()
        };
        assert_eq!(q.drain_ready(true, false), [json!({"at":7,"code":"async"})]);
        assert!(q.drain_ready(true, false).is_empty());
        assert_eq!(
            q.drain_ready(false, true),
            [json!({"at":7,"code":"ordered"})]
        );
    }
    #[test]
    fn async_can_run_while_ordered_scripts_wait() {
        let (tx, rx) = mpsc::channel();
        let id = NodeId::from_u64(1);
        let mut q = Queue {
            loading: false,
            ordered: VecDeque::from([Script::Pending(id, rx), Script::Ready(id, "second".into())]),
            asynchronous: vec![Script::Ready(id, "async".into())],
            ..Queue::default()
        };
        assert_eq!(q.drain_ready(true, true), [json!({"at":1,"code":"async"})]);
        tx.send(Some(LoadedScript {
            code: "first".into(),
            source: ScriptSource {
                url: Url::parse("https://a.test/s").unwrap(),
                policy: Default::default(),
                include: false,
                muted: false,
            },
        }))
        .unwrap();
        assert_eq!(
            q.drain_ready(true, true),
            [
                json!({"at":1,"code":"first","external":true,"moduleId":0,"moduleUrl":"https://a.test/s","muted":false}),
                json!({"at":1,"code":"second"})
            ]
        );
        assert!(q.drain_ready(true, true).is_empty());
    }
}
