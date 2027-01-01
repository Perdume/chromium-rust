// Blink ParsedSpecifier, ModulatorImplBase, ModuleMap and ModuleImportMeta.
// Network authority stays in the browser. The worker only exchanges source
// text with its parent, and never turns a URL into a filesystem operation.
use boa_engine::{
    Context, JsArgs, JsError, JsNativeError, JsResult, JsString, JsValue, Module, NativeFunction,
    js_string,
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
mod graph;
mod import_map;
use graph::Record;
type Cached = JsResult<Rc<Record>>;

// Keep the stage separate from the JS exception. A script can catch and
// rethrow a dynamic import rejection during evaluation of its own module.
#[derive(Debug)]
enum Fault {
    Fetch,
    Script { file: String, error: JsError },
}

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

// Keep options on the referring module identity, not its URL. Two inline
// scripts can share a base URL while using different credentials modes.
#[derive(Clone, Default)]
pub struct Options {
    parent: Option<u64>,
    include: bool,
    cors: bool,
    pub(crate) charset: Option<String>,
    policy: Option<String>,
}
impl Options {
    pub fn new(cross_origin: Option<&str>, policy: Option<String>) -> Self {
        Self {
            parent: None,
            cors: cross_origin.is_some(),
            charset: None,
            include: cross_origin.is_some_and(|s| s.eq_ignore_ascii_case("use-credentials")),
            policy,
        }
    }
}
#[derive(Default)]
pub struct Map {
    options: RefCell<HashMap<Module, Options>>,
    base: RefCell<String>,
    document: RefCell<Option<Url>>,
    imports: RefCell<import_map::ImportMaps>,
    dynamic: RefCell<VecDeque<Pending>>,
    // ModuleMap is keyed by request URL, even when the script's base URL
    // and the filename associated with a parse failure are redirected.
    entries: RefCell<HashMap<(Url, Kind), (String, Cached)>>,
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

pub fn document_url(cx: &Context) -> String {
    cx.downcast_module_loader::<Map>()
        .unwrap()
        .document
        .borrow()
        .as_ref()
        .map_or_else(|| "about:blank".into(), Url::to_string)
}

pub fn base(cx: &Context) -> String {
    cx.downcast_module_loader::<Map>()
        .unwrap()
        .base
        .borrow()
        .clone()
}

#[derive(Debug, boa_gc::Trace, boa_gc::Finalize, boa_engine::JsData)]
pub struct ClassicOrigin {
    pub id: u64,
    pub base: String,
    pub muted: bool,
}
impl ClassicOrigin {
    pub fn from_reply(data: &Value) -> Option<Self> {
        Some(Self {
            id: data["moduleId"].as_u64()?,
            base: data["moduleUrl"].as_str()?.to_owned(),
            muted: data["muted"] == true,
        })
    }
}
struct Loaded {
    muted: bool,
    text: String,
    id: Option<u64>,
    url: Option<String>,
}

fn request(url: &Url, kind: &str, integrity: Option<&str>, options: &Options) -> JsResult<Loaded> {
    let message = json!({"fetchModule":{
        "url":url.as_str(),"kind":kind,"integrity":integrity,
        "parent":options.parent,"include":options.include,"policy":options.policy,
        "cors":options.cors,"charset":options.charset
    }});
    let mut output = io::stdout().lock();
    writeln!(output, "{message}")
        .and_then(|_| output.flush())
        .map_err(|_| failure())?;
    drop(output);
    let mut reply = String::new();
    io::stdin().read_line(&mut reply).map_err(|_| failure())?;
    let mut data: Value = serde_json::from_str(&reply).map_err(|_| failure())?;
    match data["moduleResult"].take() {
        Value::String(text) => Ok(Loaded {
            muted: data["muted"] == true,
            text,
            id: data["moduleId"].as_u64(),
            url: data["moduleUrl"].as_str().map(str::to_owned),
        }),
        _ => Err(failure()),
    }
}

impl Map {
    fn resolve(&self, spec: &str, base: &str) -> JsResult<Url> {
        self.imports.borrow_mut().resolve(spec, base)
    }

    fn check(&self, url: &Url) -> JsResult<()> {
        if url.as_str().len() > 8192
            || !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
            || !self
                .document
                .borrow()
                .as_ref()
                .is_some_and(|origin| matches!(origin.scheme(), "http" | "https"))
        {
            return Err(failure());
        }
        Ok(())
    }

    fn options_for(&self, module: &Module) -> Options {
        self.options
            .borrow()
            .get(module)
            .cloned()
            .unwrap_or_default()
    }

    fn fetch(
        &self,
        url: Url,
        kind: Kind,
        integrity: Option<&str>,
        options: &Options,
        cx: &mut Context,
    ) -> Result<Rc<Record>, Fault> {
        self.check(&url).map_err(|_| Fault::Fetch)?;
        let key = (url, kind);
        if let Some((file, cached)) = self.entries.borrow().get(&key) {
            return cached.clone().map_err(|error| Fault::Script {
                file: file.clone(),
                error,
            });
        }
        if self.entries.borrow().len() >= 32 {
            return Err(Fault::Fetch);
        }
        // Network failures are retryable. Syntax errors belong to the
        // module record and are cached with its URL and expected type.
        let rules = self.imports.borrow();
        let integrity = integrity.or_else(|| rules.integrity(&key.0));
        let Loaded { text, id, url, .. } = request(
            &key.0,
            if kind == Kind::Json { "json" } else { "js" },
            integrity,
            options,
        )
        .map_err(|_| Fault::Fetch)?;
        let id = id.ok_or(Fault::Fetch)?;
        let file = url.ok_or(Fault::Fetch)?;
        drop(rules);
        let parsed = match kind {
            Kind::JavaScript => Record::parse(&text, &file, self, cx),
            Kind::Json => Module::parse_json(JsString::from(text), cx).map(Record::json),
        }
        .map_err(|err| match err.into_opaque(cx) {
            Ok(value) => JsError::from_opaque(value),
            Err(e) => e,
        });
        // Install the record before descending into dependencies so cycles
        // and diamond imports observe the same live export bindings.
        if let Ok(record) = &parsed
            && kind == Kind::JavaScript
        {
            self.options.borrow_mut().insert(
                record.module.clone(),
                Options {
                    parent: Some(id),
                    ..Default::default()
                },
            );
        }
        let result = parsed.clone().map_err(|error| Fault::Script {
            file: file.clone(),
            error,
        });
        self.entries.borrow_mut().insert(key, (file, parsed));
        result
    }
}

pub fn register_map(source: &str, base: &str, cx: &mut Context) {
    if source.is_empty() {
        return;
    }
    let map = cx.downcast_module_loader::<Map>().unwrap();
    match import_map::Rules::parse(source, base) {
        Ok(rules) => map.imports.borrow_mut().merge(rules),
        Err(error) => crate::events::report_at(error, base, 0, cx),
    }
}

pub struct Inline {
    record: Cached,
    line: u32,
}

pub fn prepare_inline(source: &str, url: &str, line: u32, cx: &mut Context) -> Inline {
    let map = cx.downcast_module_loader::<Map>().unwrap();
    Inline {
        record: Record::parse(source, url, &map, cx),
        line: crate::events::source_line(source, line),
    }
}

pub enum ScriptType {
    Classic(Option<String>, Options),
    Module(Option<String>, Options),
    ImportMapError,
}

struct Pending {
    node: JsObject,
    doc: JsObject,
    kind: ScriptType,
    url: String,
    inline: Option<Inline>,
}

pub fn enqueue(
    doc: &JsObject,
    node: &JsObject,
    kind: ScriptType,
    url: String,
    inline: Option<Inline>,
    cx: &Context,
) {
    cx.downcast_module_loader::<Map>()
        .unwrap()
        .dynamic
        .borrow_mut()
        .push_back(Pending {
            node: node.clone(),
            doc: doc.clone(),
            kind,
            url,
            inline,
        });
}

// Drain dynamic insertions outside the active script. Each scheduled
// evaluation reaches a microtask checkpoint before the next ordered script.
pub fn checkpoint(cx: &mut Context) -> JsResult<()> {
    let map = cx.downcast_module_loader::<Map>().unwrap();
    loop {
        crate::events::rejections::microtask_checkpoint(cx)?;
        let Some(script) = map.dynamic.borrow_mut().pop_front() else {
            return Ok(());
        };
        let target = &script.node;
        if let ScriptType::Module(integrity, options) = script.kind {
            start(
                script.inline,
                &script.url,
                Some(target),
                integrity.as_deref(),
                options,
                cx,
            );
        } else if matches!(script.kind, ScriptType::ImportMapError) {
            crate::events::emit(target, target, "error", cx)?;
        } else if let ScriptType::Classic(integrity, options) = script.kind {
            let code = Url::parse(&script.url)
                .map_err(|_| failure())
                .and_then(|url| {
                    map.check(&url)?;
                    let loaded = request(&url, "classic", integrity.as_deref(), &options)?;
                    Ok((
                        loaded.text,
                        ClassicOrigin {
                            id: loaded.id.ok_or_else(failure)?,
                            base: loaded.url.ok_or_else(failure)?,
                            muted: loaded.muted,
                        },
                    ))
                });
            let event = if let Ok((text, origin)) = code {
                crate::events::dom::external(
                    &script.doc,
                    Some(target),
                    &text,
                    &script.url,
                    origin,
                    cx,
                );
                crate::events::rejections::microtask_checkpoint(cx)?;
                "load"
            } else {
                "error"
            };
            crate::events::emit(target, target, event, cx)?;
        }
    }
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
        let classic = match &referrer {
            Referrer::Script(script) => script.host_defined().get::<ClassicOrigin>(),
            _ => None,
        };
        let from = classic
            .map(|s| s.base.as_str())
            .or_else(|| referrer.path().and_then(Path::to_str))
            .unwrap_or(&base);
        let url = self.resolve(&request.specifier().to_std_string_lossy(), from)?;
        drop(base);
        let cx = &mut context.borrow_mut();
        let options = match &referrer {
            Referrer::Module(module) => self.options_for(module),
            _ => Options {
                parent: classic.map(|s| s.id),
                ..Options::default()
            },
        };
        self.fetch(url, kind, None, &options, cx)
            .and_then(|record| record.prepare(&self, cx))
            .map_err(|fault| match fault {
                Fault::Fetch => JsNativeError::typ()
                    .with_message("Module fetch failed")
                    .into(),
                Fault::Script { error, .. } => error,
            })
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
                    let result = cx
                        .downcast_module_loader::<Map>()
                        .unwrap()
                        .resolve(&spec, &base.to_std_string_lossy())?;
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
    inline: Option<Inline>,
    url: &str,
    element: Option<&JsObject>,
    integrity: Option<&str>,
    options: Options,
    cx: &mut Context,
) {
    let map = cx.downcast_module_loader::<Map>().unwrap();
    let external = inline.is_none();
    let line = inline.as_ref().map_or(0, |item| item.line);
    let at_root = |error| Fault::Script {
        file: url.into(),
        error,
    };
    let record = match inline {
        Some(item) => item.record.map_err(at_root).inspect(|record| {
            if options.include || options.policy.is_some() {
                map.options
                    .borrow_mut()
                    .insert(record.module.clone(), options);
            }
        }),
        None => Url::parse(url)
            .map_err(|_| Fault::Fetch)
            .and_then(|u| map.fetch(u, Kind::JavaScript, integrity, &options, cx)),
    };
    let result = record.and_then(|m| m.prepare(&map, cx)).and_then(|m| {
        evaluate(&m, cx).map_err(|error| Fault::Script {
            file: m.path().and_then(Path::to_str).unwrap_or(url).into(),
            error,
        })
    });
    let event = match result {
        Ok(()) => "load",
        Err(Fault::Fetch) => "error",
        Err(Fault::Script { file, error }) => {
            // Parse, link and execution failures are reported to the
            // global object. The external script itself still loaded.
            let line = if file == url { line } else { 0 };
            crate::events::report_at(error, &file, line, cx);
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
    loaded.mark_handled();
    cx.run_jobs()?;
    match loaded.state() {
        PromiseState::Rejected(reason) => return Err(JsError::from_opaque(reason)),
        PromiseState::Pending => return Err(failure()),
        PromiseState::Fulfilled(_) => {}
    }
    m.link(cx)?;
    let result = m.evaluate(cx)?;
    result.mark_handled();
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

    #[test]
    #[ignore = "run upstream/compare-module-credentials.sh"]
    fn module_credentials() {
        let vectors =
            std::fs::read_to_string(std::env::var("CHROMIUM_MODULE_CREDENTIALS").unwrap()).unwrap();
        assert_eq!(vectors.lines().count(), 16393);
        for line in vectors.lines() {
            let (include, value) = line.split_once('|').unwrap();
            let attr = (value != "-").then_some(value);
            assert_eq!(Options::new(attr, None).include, include == "1", "{line}");
        }
        eprintln!("Blink matched 16393 module credential decisions");
    }
}
