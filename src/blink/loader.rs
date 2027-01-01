// Parser-inserted classic scripts. Rust port of ScriptLoader's preparation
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

// third_party/blink/common/mime_util/mime_util.cc
const JS_MIME: &[&str] = &[
    "application/ecmascript",
    "application/javascript",
    "application/x-ecmascript",
    "application/x-javascript",
    "text/ecmascript",
    "text/javascript",
    "text/javascript1.0",
    "text/javascript1.1",
    "text/javascript1.2",
    "text/javascript1.3",
    "text/javascript1.4",
    "text/javascript1.5",
    "text/jscript",
    "text/livescript",
    "text/x-ecmascript",
    "text/x-javascript",
];
fn javascript(mime: &str) -> bool {
    JS_MIME.iter().any(|v| mime.eq_ignore_ascii_case(v))
}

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

fn classic(typ: Option<&str>, language: Option<&str>) -> bool {
    match typ {
        None => language.is_none_or(|s| s.is_empty() || javascript(&format!("text/{s}"))),
        Some("") => true,
        Some(value) => javascript(value.trim()),
    }
}

fn supported_event(target: Option<&str>, event: Option<&str>) -> bool {
    let (Some(target), Some(event)) = (target, event) else {
        return true;
    };
    target.trim().eq_ignore_ascii_case("window")
        && ["onload", "onload()"]
            .iter()
            .any(|name| event.trim().eq_ignore_ascii_case(name))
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
    Ready(String),
    Pending(Receiver<Option<String>>),
}
impl Script {
    fn ready(&mut self) -> bool {
        if let Self::Pending(rx) = self {
            match rx.try_recv() {
                Ok(code) => *self = Self::Ready(code.unwrap_or_default()),
                Err(TryRecvError::Disconnected) => *self = Self::Ready(String::new()),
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
    loading: bool,
}

impl Queue {
    pub fn prepare(doc: &BaseDocument, url: &str, resources: &Resources) -> Self {
        let mut queue = Self::default();
        let mut deferred = VecDeque::new();
        let Ok(origin) = Url::parse(url) else {
            return queue;
        };
        let mut base = origin.clone();
        let mut base_found = false;
        let mut remaining = 16;
        for id in doc
            .query_selector_all("base[href],script")
            .unwrap_or_default()
        {
            let Some(node) = doc.get_node(id) else {
                continue;
            };
            let Some(el) = node.element_data() else {
                continue;
            };
            let attr = |name: &str| el.attr(LocalName::from(name));
            if &*el.name.local == "base" {
                if !base_found {
                    base_found = true;
                    if let Some(href) = attr("href")
                        && let Ok(next) = origin.join(href)
                    {
                        base = next
                    }
                }
                continue;
            }
            if !classic(attr("type"), attr("language"))
                || attr("nomodule").is_some()
                || !supported_event(attr("for"), attr("event"))
            {
                continue;
            }
            let Some(src) = attr("src") else {
                let text = node.text_content();
                if !text.is_empty() {
                    queue.ordered.push_back(Script::Ready(text));
                }
                continue;
            };
            if remaining == 0 || attr("integrity").is_some_and(|s| !s.is_empty()) {
                continue;
            }
            let Some(script_url) = resolve(&origin, &base, src) else {
                continue;
            };
            remaining -= 1;
            let pending =
                Script::Pending(resources.script(script_url, attr("charset").map(str::to_owned)));
            if attr("async").is_some() {
                queue.asynchronous.push(pending);
            } else if attr("defer").is_some() {
                deferred.push_back(pending);
            } else {
                queue.ordered.push_back(pending);
            }
        }
        if !queue.ordered.is_empty() || !deferred.is_empty() || !queue.asynchronous.is_empty() {
            // HTMLDocumentParser::PrepareToStopParsing switches to interactive
            // before deferred scripts. Document::FinishedParsing fires after them.
            queue.loading = true;
            queue.ordered.push_back(Script::Phase("interactive"));
            queue.ordered.append(&mut deferred);
            queue.ordered.push_back(Script::Phase("DOMContentLoaded"));
        }
        queue
    }
    pub fn drain_ready(&mut self, resources_ready: bool) -> Vec<Value> {
        let mut batch = Vec::new();
        while self.ordered.front_mut().is_some_and(Script::ready) {
            match self.ordered.pop_front() {
                Some(Script::Ready(code)) if !code.is_empty() => batch.push(Value::String(code)),
                Some(Script::Phase(event)) => batch.push(json!({"phase":event})),
                _ => {}
            }
        }
        self.asynchronous.retain_mut(|script| {
            if !script.ready() {
                return true;
            }
            if let Script::Ready(code) = script
                && !code.is_empty()
            {
                batch.push(Value::String(std::mem::take(code)));
            }
            false
        });
        if self.loading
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
        let mut q = Queue {
            loading: false,
            ordered: VecDeque::from([Script::Pending(rx), Script::Ready("second".into())]),
            asynchronous: vec![Script::Ready("async".into())],
        };
        assert_eq!(q.drain_ready(true), ["async"]);
        tx.send(Some("first".into())).unwrap();
        assert_eq!(q.drain_ready(true), ["first", "second"]);
        assert!(q.drain_ready(true).is_empty());
    }
}
