// Blink ParsedSpecifier, ModulatorImplBase, ModuleMap and ModuleImportMeta.
// Network authority stays in the browser. The worker only exchanges source
// text with its parent, and never turns a URL into a filesystem operation.
use boa_engine::{
    Context, JsArgs, JsError, JsNativeError, JsResult, JsString, JsValue, Module, NativeFunction,
    Source, js_string,
    module::{ModuleLoader, ModuleRequest, Referrer},
    object::{FunctionObjectBuilder, JsObject},
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    io::{self, Write},
    path::Path,
    rc::Rc,
};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    JavaScript,
    Json,
}

fn failure() -> JsError {
    JsNativeError::typ()
        .with_message("Unable to resolve or load a module")
        .into()
}

fn resolve(spec: &str, base: &str) -> JsResult<Url> {
    if let Ok(absolute) = Url::parse(spec) {
        return Ok(absolute);
    }
    if !(spec.starts_with('/') || spec.starts_with("./") || spec.starts_with("../")) {
        return Err(failure());
    }
    Url::parse(base)
        .and_then(|url| url.join(spec))
        .map_err(|_| failure())
}

#[derive(Default)]
pub struct Map {
    base: RefCell<String>,
    document: RefCell<Option<Url>>,
    dynamic: RefCell<VecDeque<Pending>>,
    fetch_errors: RefCell<VecDeque<JsValue>>,
    entries: RefCell<HashMap<(Url, Kind), JsResult<Module>>>,
}

pub fn init(data: &Value, cx: &Context) {
    let map = cx.downcast_module_loader::<Map>().unwrap();
    if let Some(doc) = data["documentUrl"].as_str() {
        *map.document.borrow_mut() = Url::parse(doc).ok();
    }
    if let Some(base) = data["base"].as_str() {
        *map.base.borrow_mut() = base.into();
    }
}

pub fn base(cx: &Context) -> String {
    cx.downcast_module_loader::<Map>()
        .unwrap()
        .base
        .borrow()
        .clone()
}

fn request(url: &Url, kind: &str) -> JsResult<String> {
    let message = json!({"fetchModule":{"url":url.as_str(),"kind":kind}});
    let mut output = io::stdout().lock();
    writeln!(output, "{message}")
        .and_then(|_| output.flush())
        .map_err(|_| failure())?;
    drop(output);
    let mut reply = String::new();
    io::stdin().read_line(&mut reply).map_err(|_| failure())?;
    let mut data: Value = serde_json::from_str(&reply).map_err(|_| failure())?;
    match data["moduleResult"].take() {
        Value::String(code) => Ok(code),
        _ => Err(failure()),
    }
}

impl Map {
    fn check(&self, url: &Url) -> JsResult<()> {
        if url.as_str().len() > 8192
            || !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || !self
                .document
                .borrow()
                .as_ref()
                .is_some_and(|origin| origin.origin() == url.origin())
        {
            return Err(failure());
        }
        Ok(())
    }

    // Keep the rejection object itself. A user-thrown TypeError must
    // never be mistaken for failure to fetch a module graph.
    fn fetch_error(&self, cx: &mut Context) -> JsError {
        let value = JsNativeError::typ()
            .with_message("Module fetch failed")
            .into_opaque(cx);
        let mut recent = self.fetch_errors.borrow_mut();
        if recent.len() == 64 {
            recent.pop_front();
        }
        recent.push_back(value.clone().into());
        JsError::from_opaque(value.into())
    }

    fn fetch(&self, url: Url, kind: Kind, cx: &mut Context) -> JsResult<Module> {
        self.check(&url).map_err(|_| self.fetch_error(cx))?;
        let key = (url, kind);
        if let Some(cached) = self.entries.borrow().get(&key) {
            return cached.clone();
        }
        if self.entries.borrow().len() >= 32 {
            return Err(self.fetch_error(cx));
        }
        // Network failures are retryable. Syntax errors belong to the
        // module record and are cached with its URL and expected type.
        let text = request(&key.0, if kind == Kind::Json { "json" } else { "js" })
            .map_err(|_| self.fetch_error(cx))?;
        let parsed = match kind {
            Kind::JavaScript => parse(&text, key.0.as_str(), cx),
            Kind::Json => Module::parse_json(JsString::from(text), cx),
        }
        .map_err(|err| match err.into_opaque(cx) {
            Ok(value) => JsError::from_opaque(value),
            Err(e) => e,
        });
        // Install the record before descending into dependencies so cycles
        // and diamond imports observe the same live export bindings.
        self.entries.borrow_mut().insert(key, parsed.clone());
        parsed
    }
}

struct Pending {
    node: JsObject,
    doc: JsObject,
    module: bool,
    url: String,
    inline: Option<String>,
}

pub fn enqueue(
    doc: &JsObject,
    node: &JsObject,
    module: bool,
    url: String,
    inline: Option<String>,
    cx: &Context,
) {
    cx.downcast_module_loader::<Map>()
        .unwrap()
        .dynamic
        .borrow_mut()
        .push_back(Pending {
            node: node.clone(),
            doc: doc.clone(),
            module,
            url,
            inline,
        });
}

// Drain dynamic insertions outside the active script. Each scheduled
// evaluation reaches a microtask checkpoint before the next ordered script.
pub fn checkpoint(cx: &mut Context) -> JsResult<()> {
    let map = cx.downcast_module_loader::<Map>().unwrap();
    loop {
        cx.run_jobs()?;
        let Some(script) = map.dynamic.borrow_mut().pop_front() else {
            return Ok(());
        };
        let target = &script.node;
        if script.module {
            start(script.inline.as_deref(), &script.url, Some(target), 0, cx);
        } else {
            let code = Url::parse(&script.url)
                .map_err(|_| failure())
                .and_then(|url| {
                    map.check(&url)?;
                    request(&url, "classic")
                });
            let event = if let Ok(text) = code {
                crate::events::dom::execute(&script.doc, Some(target), &text, &script.url, 1, cx);
                cx.run_jobs()?;
                "load"
            } else {
                "error"
            };
            crate::events::emit(target, target, event, cx)?;
        }
    }
}

fn parse(source: &str, url: &str, cx: &mut Context) -> JsResult<Module> {
    Module::parse(
        Source::from_bytes(source).with_path(Path::new(url)),
        None,
        cx,
    )
}

impl ModuleLoader for Map {
    async fn load_imported_module(
        self: Rc<Self>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut Context>,
    ) -> JsResult<Module> {
        let kind = match request.attributes() {
            [] => Kind::JavaScript,
            [attr] if attr.key() == "type" && attr.value() == "json" => Kind::Json,
            _ => return Err(failure()),
        };
        let base = self.base.borrow();
        let from = referrer.path().and_then(Path::to_str).unwrap_or(&base);
        let url = resolve(&request.specifier().to_std_string_lossy(), from)?;
        drop(base);
        self.fetch(url, kind, &mut context.borrow_mut())
    }

    fn init_import_meta(self: Rc<Self>, meta: &JsObject, module: &Module, cx: &mut Context) {
        let Some(url) = module.path().and_then(Path::to_str) else {
            return;
        };
        let url = JsString::from(url);
        let resolve_fn = FunctionObjectBuilder::new(
            cx.realm(),
            NativeFunction::from_copy_closure_with_captures(
                |_, args, base: &JsString, cx| {
                    let spec = args
                        .get_or_undefined(0)
                        .to_string(cx)?
                        .to_std_string_lossy();
                    let result = resolve(&spec, &base.to_std_string_lossy())?;
                    Ok(JsString::from(result.as_str()).into())
                },
                url.clone(),
            ),
        )
        .name(js_string!("resolve"))
        .length(1)
        .build();
        let _ = meta.create_data_property_or_throw(js_string!("url"), url, cx);
        let _ = meta.create_data_property_or_throw(js_string!("resolve"), resolve_fn, cx);
    }
}

// A module never becomes document.currentScript. Inline scripts get a
// fresh module record, while <script src> shares the document module map.
pub fn start(
    source: Option<&str>,
    url: &str,
    element: Option<&JsObject>,
    line: u32,
    cx: &mut Context,
) {
    let map = cx.downcast_module_loader::<Map>().unwrap();
    let external = source.is_none();
    let record = match source {
        Some(text) => parse(text, url, cx),
        None => Url::parse(url)
            .map_err(|_| map.fetch_error(cx))
            .and_then(|u| map.fetch(u, Kind::JavaScript, cx)),
    };
    let event = match record.and_then(|m| evaluate(&m, cx)) {
        Ok(()) => "load",
        Err(e)
            if e.as_opaque().is_some_and(|reason| {
                map.fetch_errors
                    .borrow()
                    .iter()
                    .any(|v| JsValue::same_value(v, reason))
            }) =>
        {
            "error"
        }
        Err(e) => {
            // Parse, link and execution failures are reported to the
            // global object. The external script itself still loaded.
            let line = source.map_or(0, |s| crate::events::source_line(s, line));
            crate::events::report_at(e, url, line, cx);
            "load"
        }
    };
    if let Some(target) = element
        && (external || event == "error")
        && let Err(e) = crate::events::emit(target, target, event, cx)
    {
        crate::report_exception(e, cx);
    }
}

fn evaluate(m: &Module, cx: &mut Context) -> JsResult<()> {
    use boa_engine::builtins::promise::PromiseState;
    let loaded = m.load(cx);
    cx.run_jobs()?;
    match loaded.state() {
        PromiseState::Rejected(reason) => return Err(JsError::from_opaque(reason)),
        PromiseState::Pending => return Err(failure()),
        PromiseState::Fulfilled(_) => {}
    }
    m.link(cx)?;
    let result = m.evaluate(cx)?;
    cx.run_jobs()?;
    match result.state() {
        PromiseState::Rejected(reason) => return Err(JsError::from_opaque(reason)),
        PromiseState::Pending => {
            // An unresolved top-level await does not block the load event.
            let reject = NativeFunction::from_fn_ptr(|_, args, cx| {
                crate::report_exception(JsError::from_opaque(args.get_or_undefined(0).clone()), cx);
                Ok(JsValue::undefined())
            })
            .to_js_function(cx.realm());
            result.catch(reject, cx)?;
        }
        PromiseState::Fulfilled(_) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_like_specifiers() {
        let base = "https://example.test/m/a.mjs";
        for (spec, expected) in [
            ("./b", "https://example.test/m/b"),
            ("../b?x#y", "https://example.test/b?x#y"),
            ("//other.test/c", "https://other.test/c"),
            ("data:text/javascript,42", "data:text/javascript,42"),
        ] {
            assert_eq!(resolve(spec, base).unwrap().as_str(), expected);
        }
        for bad in ["", "x", "a.js", ".", "..", "?x", "#id", " ./x", "http://["] {
            assert!(resolve(bad, base).is_err());
        }
        assert!(resolve("./x", "about:blank").is_err());
    }
}
