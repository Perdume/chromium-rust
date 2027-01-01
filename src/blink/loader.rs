// Parser-inserted classics and self-contained inline modules. Rust port of ScriptLoader's preparation
// and scheduling decisions and AllowedByNosniff. See upstream/NOTICES.
use crate::network::Resources;
use blitz_dom::BaseDocument;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::mpsc::{Receiver, TryRecvError},
};
use url::Url;
use web_atoms::LocalName;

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

// Cross-origin script fetches need CORS, CSP, credential and integrity handling.
// Restrict this loader to the document's own HTTP(S) origin; never follow redirects.
fn resolve(origin: &Url, base: &Url, src: &str) -> Option<Url> {
    let src = src.trim_matches([' ', '\n', '\r', '\t', '\x0c']);
    if src.is_empty() {
        return None;
    }
    let url = base.join(src).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || url.origin() != origin.origin()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    Some(url)
}

enum Script {
    Phase(&'static str),
    Ready(NodeId, String),
    Module(String),
    Pending(NodeId, Receiver<Option<String>>),
}
impl Script {
    fn ready(&mut self) -> bool {
        if let Self::Pending(id, rx) = self {
            match rx.try_recv() {
                Ok(code) => *self = Self::Ready(*id, code.unwrap_or_default()),
                Err(TryRecvError::Disconnected) => *self = Self::Ready(*id, String::new()),
                Err(TryRecvError::Empty) => return false,
            }
        }
        true
    }
}

#[derive(Default)]
pub struct Queue {
    ordered: VecDeque<Script>,
    asynchronous: Vec<Script>,
    deferred: VecDeque<Script>,
    loading: bool,
    parser: Option<Box<tree::Stream>>,
    origin: Option<Url>,
    resources: Option<Arc<Resources>>,
    remaining: u8,
}

impl Queue {
    pub fn new(doc: &BaseDocument, source: &str, url: &str, resources: Arc<Resources>) -> Self {
        Self {
            parser: Some(Box::new(tree::Stream::new(doc, source))),
            origin: Url::parse(url).ok(),
            resources: Some(resources),
            remaining: 16,
            ..Self::default()
        }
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
        if let Some(id) = self.parser.as_mut().unwrap().advance(doc, doctype, order) {
            if self.resources.is_some() {
                self.prepare(doc, id);
            }
        } else {
            self.parser = None;
            self.resources = None;
            if self.loading {
                // PrepareToStopParsing precedes deferred classics and FinishedParsing.
                self.ordered.push_back(Script::Phase("interactive"));
                self.ordered.append(&mut self.deferred);
                self.ordered.push_back(Script::Phase("DOMContentLoaded"));
            }
        }
        true
    }
    fn prepare(&mut self, doc: &BaseDocument, id: NodeId) {
        let Some(node) = doc.get_node(id) else { return };
        let mut ancestor = node;
        while let Some(parent) = ancestor.parent.and_then(|p| doc.get_node(p)) {
            ancestor = parent;
        }
        if ancestor.id != doc.root_node().id {
            return;
        }
        let Some(el) = node.element_data() else {
            return;
        };
        let attr = |name: &str| el.attr(LocalName::from(name));
        if attr("type").is_some_and(|s| s.eq_ignore_ascii_case("module")) {
            // GetScriptSchedulingTypePerSpec schedules parser modules with
            // deferred scripts unless explicitly async. No module fetches.
            if attr("src").is_none() {
                let source = node.text_content();
                if !source.is_empty() {
                    self.loading = true;
                    let module = Script::Module(source);
                    if attr("async").is_some() {
                        self.asynchronous.push(module);
                    } else {
                        self.deferred.push_back(module);
                    }
                }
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
                self.ordered.push_back(Script::Ready(id, source))
            }
            return;
        };
        if self.remaining == 0 || attr("integrity").is_some_and(|s| !s.is_empty()) {
            return;
        }
        let Some(origin) = self.origin.as_ref() else {
            return;
        };
        let base = doc
            .query_selector_all("base[href]")
            .unwrap_or_default()
            .first()
            .and_then(|&id| {
                doc.get_node(id)?
                    .element_data()?
                    .attr(LocalName::from("href"))
            })
            .and_then(|href| origin.join(href).ok());
        let Some(url) = resolve(origin, base.as_ref().unwrap_or(origin), src) else {
            return;
        };
        self.remaining -= 1;
        self.loading = true;
        let pending = Script::Pending(
            id,
            self.resources
                .as_ref()
                .unwrap()
                .script(url, attr("charset").map(str::to_owned)),
        );
        if attr("async").is_some() {
            self.asynchronous.push(pending)
        } else if attr("defer").is_some() {
            self.deferred.push_back(pending)
        } else {
            self.ordered.push_back(pending)
        }
    }
    pub fn drain_ready(&mut self, resources_ready: bool) -> Vec<Value> {
        let mut batch = Vec::new();
        while self.ordered.front_mut().is_some_and(Script::ready) {
            match self.ordered.pop_front() {
                Some(Script::Ready(id, code)) if !code.is_empty() => {
                    batch.push(json!({"at":id.as_u64(),"code":code}))
                }
                Some(Script::Module(code)) => batch.push(json!({"module":code})),
                Some(Script::Phase(event)) => batch.push(json!({"phase":event})),
                _ => {}
            }
        }
        self.asynchronous.retain_mut(|script| {
            if !script.ready() {
                return true;
            }
            if let Script::Module(code) = script {
                batch.push(json!({"module":code}));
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
            && resources_ready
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
    fn async_can_run_while_ordered_scripts_wait() {
        let (tx, rx) = mpsc::channel();
        let id = NodeId::from_u64(1);
        let mut q = Queue {
            loading: false,
            ordered: VecDeque::from([Script::Pending(id, rx), Script::Ready(id, "second".into())]),
            asynchronous: vec![Script::Ready(id, "async".into())],
            ..Queue::default()
        };
        assert_eq!(q.drain_ready(true), [json!({"at":1,"code":"async"})]);
        tx.send(Some("first".into())).unwrap();
        assert_eq!(
            q.drain_ready(true),
            [
                json!({"at":1,"code":"first"}),
                json!({"at":1,"code":"second"})
            ]
        );
        assert!(q.drain_ready(true).is_empty());
    }
}
