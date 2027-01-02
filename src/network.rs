pub(crate) const USER_AGENT: &str = concat!(
    "ChromiumRust/",
    env!("CARGO_PKG_VERSION"),
    " (Linux; Blitz)"
);
mod cors;
mod sheets;
pub(crate) use sheets::Sheets;
mod fetch;
mod redirect;
mod referrer;
mod script;
pub(crate) use fetch::resolve;
pub use script::{ScriptRequest, ScriptSource};
pub struct LoadedScript {
    pub code: String,
    pub source: ScriptSource,
}
impl LoadedScript {
    pub fn frame(self, sources: &mut Vec<ScriptSource>) -> Value {
        let base = if self.source.muted {
            "about:blank"
        } else {
            self.source.url.as_str()
        };
        let data = serde_json::json!({"code":self.code,"moduleId":sources.len(),"moduleUrl":base,"muted":self.source.muted});
        sources.push(self.source);
        data
    }
}
use blitz_traits::net::{DataUriNetProvider, NetHandler, NetProvider, Request};
pub use fetch::Fetch;
pub use referrer::Policy;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use ureq::ResponseExt;
use ureq::tls::{PemItem, RootCerts, TlsConfig};
use url::Url;

#[derive(Clone)]
pub struct Client {
    web: ureq::Agent,
    preflights: Arc<Mutex<cors::Cache>>,
}

impl Client {
    pub fn new() -> Self {
        let mut tls = TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(rustls_rustcrypto::provider()));
        let path = std::env::var_os("SSL_CERT_FILE")
            .unwrap_or_else(|| "/etc/ssl/certs/ca-certificates.crt".into());
        if let Ok(data) = std::fs::read(path) {
            let certs: Vec<_> = ureq::tls::parse_pem(&data)
                .filter_map(|item| match item.ok()? {
                    PemItem::Certificate(c) => Some(c),
                    _ => None,
                })
                .collect();
            if !certs.is_empty() {
                tls = tls.root_certs(RootCerts::new_with_certs(&certs));
            }
        }
        let config = ureq::Agent::config_builder()
            .tls_config(tls.build())
            .timeout_global(Some(Duration::from_secs(14)))
            .max_redirects(6)
            .save_redirect_history(true)
            .user_agent(USER_AGENT)
            .build();
        Self {
            web: config.into(),
            preflights: Default::default(),
        }
    }
    fn get(&self, url: &Url) -> Result<ureq::http::Response<ureq::Body>, String> {
        self.get_render(url, false)
    }
    fn get_render(
        &self,
        url: &Url,
        sheet: bool,
    ) -> Result<ureq::http::Response<ureq::Body>, String> {
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("HTTP 또는 HTTPS 주소만 허용됩니다.".into());
        }
        let mut request = self.web.get(url.as_str());
        if sheet {
            request = request.header("accept", sheets::ACCEPT);
        }
        let response = request.call().map_err(|e| e.to_string())?;
        if sheet {
            sheets::check(&response)?;
        }
        Ok(response)
    }
    pub fn page(&self, url: &Url) -> Result<(String, String, Policy), String> {
        let mut response = self.get(url)?;
        let policy = Policy::from_headers(response.headers()).unwrap_or_default();
        let dest = response.get_uri().to_string();
        let mime = response
            .body()
            .mime_type()
            .unwrap_or("text/html")
            .to_ascii_lowercase();
        let label = response.body().charset().map(str::to_owned);
        let bytes = response
            .body_mut()
            .with_config()
            .limit(8_000_000)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        let source = crate::blink::decoder::decode(&bytes, &mime, label.as_deref());
        if mime.starts_with("text/plain") || mime.starts_with("application/json") {
            return Ok((
                dest,
                format!(
                    "<pre style='white-space:pre-wrap'>{}</pre>",
                    crate::engine::escape(&source)
                ),
                policy,
            ));
        }
        if !matches!(
            mime.as_str(),
            "text/html" | "application/xhtml+xml" | "image/svg+xml"
        ) {
            return Err(format!("지원하지 않는 형식입니다. {mime}"));
        }
        Ok((dest, source, policy))
    }

    fn read_script(&self, url: &Url, mut kind: ScriptKind) -> Option<LoadedScript> {
        let mut final_url = url.clone();
        let module = matches!(kind, ScriptKind::Module { .. });
        let (request, integrity) = match &mut kind {
            ScriptKind::Classic {
                request, integrity, ..
            }
            | ScriptKind::Module {
                request, integrity, ..
            } => (request, integrity),
        };
        let mut response = request.load(&self.web, &mut final_url, integrity)?;
        let source = request.source(&final_url, module.then_some(response.headers()));
        if !response.status().is_success() {
            return None;
        }
        let nosniff = response
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("nosniff"));
        let mime = response.body().mime_type().unwrap_or("");
        let label = match &kind {
            ScriptKind::Classic { charset, .. } => {
                if !crate::blink::loader::allowed_response(mime, nosniff || source.muted) {
                    return None;
                }
                response
                    .body()
                    .charset()
                    .map(str::to_owned)
                    .or_else(|| charset.clone())
            }
            ScriptKind::Module { json, .. } => {
                // ModuleScriptFetcher checks the actual Content-Type even
                // without nosniff. A module is always decoded as UTF-8.
                if !crate::blink::loader::module_mime(mime, *json) {
                    return None;
                }
                None
            }
        };
        let bytes = response
            .body_mut()
            .with_config()
            .limit(1_000_000)
            .read_to_vec()
            .ok()?;
        let integrity = match &kind {
            ScriptKind::Module { integrity, .. } | ScriptKind::Classic { integrity, .. } => {
                integrity
            }
        };
        if !crate::blink::integrity::verify(integrity, &bytes) {
            return None;
        }
        if module {
            return Some(LoadedScript {
                source,
                code: String::from_utf8_lossy(
                    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes),
                )
                .into_owned(),
            });
        }
        Some(LoadedScript {
            source,
            code: crate::blink::decoder::decode(&bytes, "text/javascript", label.as_deref()),
        })
    }

    pub fn resources(&self) -> Arc<Resources> {
        // A script can pause for a module while its Fetch channel is full.
        // Keep module and document loads independent of those blocked writers.
        let (downloads, ready) = mpsc::sync_channel::<Download>(64);
        let ready = Arc::new(Mutex::new(ready));
        for _ in 0..4 {
            let agent = self.clone();
            let ready = ready.clone();
            std::thread::spawn(move || {
                loop {
                    let job = ready.lock().unwrap().recv();
                    let Ok(Download(input, sender, owner)) = job else {
                        break;
                    };
                    let result = input.load(&agent, &owner, &sender);
                    let _ = sender.send(result);
                }
            });
        }
        let (tx, rx) = mpsc::sync_channel::<Job>(64);
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let agent = self.clone();
            let rx = rx.clone();
            std::thread::spawn(move || {
                loop {
                    let job = rx.lock().unwrap().recv();
                    let (request, handler, tracker, image, mut sheets) = match job {
                        Err(_) => break,
                        Ok(Job::Render(req, handler, tracker, image, sheets)) => {
                            (req, handler, tracker, image, sheets)
                        }
                        Ok(Job::Script(url, kind, sender, tracker)) => {
                            let _ = sender.send(agent.read_script(&url, kind));
                            tracker.complete();
                            continue;
                        }
                    };
                    let uri = request.url.to_string();
                    let result = agent
                        .get_render(&request.url, sheets::is_sheet(&request))
                        .and_then(|mut response| {
                            let dest = response.get_uri().to_string();
                            // The image provider must also check this request's
                            // origin against the document before sharing bytes.
                            let mut capture = None;
                            if image.is_some() || sheets.is_some() {
                                let origin = request.url.origin();
                                let allowed = response.get_redirect_history().is_some_and(|h| {
                                    !h.is_empty()
                                        && h.iter().all(|hop| {
                                            Url::parse(&hop.to_string())
                                                .is_ok_and(|u| u.origin() == origin)
                                        })
                                });
                                if let Some(clean) = image {
                                    clean.store(allowed, Ordering::Release);
                                }
                                if allowed
                                    && sheets
                                        .as_ref()
                                        .is_some_and(|load| load.accepts(&request.url))
                                {
                                    capture = sheets.as_mut();
                                }
                            }
                            let charset = response.body().charset().map(str::to_owned);
                            response
                                .body_mut()
                                .with_config()
                                .limit(5_000_000)
                                .read_to_vec()
                                .map(|bytes| {
                                    if let Some(sheets) = capture {
                                        sheets.store(&dest, &bytes, charset.as_deref());
                                    }
                                    (dest, bytes)
                                })
                                .map_err(|e| e.to_string())
                        });
                    match result {
                        Ok((dest, bytes)) => {
                            let deliver = || handler.bytes(dest, bytes.into());
                            if let Some(load) = sheets.as_mut() {
                                load.deliver(deliver)
                            } else {
                                deliver()
                            }
                        }
                        Err(e) => handler.error(uri, e),
                    }
                    drop(sheets);
                    tracker.complete();
                }
            });
        }
        Arc::new(Resources {
            tx,
            downloads,
            tracker: Arc::default(),
            sheets: None,
            defer_fonts: false,
        })
    }
}

#[derive(Default)]
pub struct Tracker {
    pub pending: AtomicUsize,
    pub revision: AtomicUsize,
}
impl Tracker {
    fn complete(&self) {
        self.revision.fetch_add(1, Ordering::SeqCst);
        self.pending.fetch_sub(1, Ordering::SeqCst);
    }
}
pub enum ScriptKind {
    Classic {
        request: Box<ScriptRequest>,
        charset: Option<String>,
        integrity: String,
    },
    Module {
        request: Box<ScriptRequest>,
        json: bool,
        integrity: String,
    },
}
struct Download(Fetch, mpsc::SyncSender<Option<Value>>, std::sync::Weak<()>);
enum Job {
    Render(
        Request,
        Box<dyn NetHandler>,
        Arc<Tracker>,
        Option<Arc<AtomicBool>>,
        Option<Box<sheets::Load>>,
    ),
    Script(
        Url,
        ScriptKind,
        mpsc::Sender<Option<LoadedScript>>,
        Arc<Tracker>,
    ),
}
// Dropping a document or aborting the fetch invalidates queued jobs and
// prevents another redirect hop once an in-flight socket operation returns.
pub struct FetchHandle {
    pub rx: mpsc::Receiver<Option<Value>>,
    pub keepalive_bytes: usize,
    _owner: Arc<()>,
}

#[derive(Clone)]
pub struct Resources {
    defer_fonts: bool,
    pub(crate) sheets: Option<Arc<Sheets>>,
    downloads: mpsc::SyncSender<Download>,
    tx: mpsc::SyncSender<Job>,
    pub tracker: Arc<Tracker>,
}
impl Resources {
    pub(crate) fn for_document(&self, url: &str, defer_fonts: bool) -> Arc<Self> {
        let mut resources = self.clone();
        resources.defer_fonts = defer_fonts;
        resources.sheets = Url::parse(url).ok().map(|url| Arc::new(Sheets::new(&url)));
        Arc::new(resources)
    }
    pub fn window_fetch(&self, input: Fetch, inflight: usize) -> Option<FetchHandle> {
        // ResourceFetcher::kKeepaliveInflightBytesQuota counts bytes across
        // pending requests for this document, including the encoded boundary.
        let keepalive_bytes = input.keepalive_bytes;
        if inflight.checked_add(keepalive_bytes)? > 64 * 1024 {
            return None;
        }
        // Limit the backlog while the document is busy or blocked on a module.
        let (tx, rx) = mpsc::sync_channel(4);
        let owner = Arc::new(());
        let _ = self
            .downloads
            .try_send(Download(input, tx, Arc::downgrade(&owner)));
        Some(FetchHandle {
            rx,
            _owner: owner,
            keepalive_bytes,
        })
    }
    pub fn script(&self, url: Url, kind: ScriptKind) -> mpsc::Receiver<Option<LoadedScript>> {
        let (tx, rx) = mpsc::channel();
        self.tracker.pending.fetch_add(1, Ordering::SeqCst);
        if self
            .tx
            .try_send(Job::Script(url, kind, tx, self.tracker.clone()))
            .is_err()
        {
            self.tracker.complete();
        }
        rx
    }
}
impl NetProvider for Resources {
    fn fetch(&self, doc: usize, req: Request, handler: Box<dyn NetHandler>) {
        // Blitz starts every @font-face URL as the sheet is parsed.
        // For documents with a FontFaceSet, only the selected sources
        // should load, via the worker's separate window_fetch path.
        if self.defer_fonts
            && req
                .headers
                .get("sec-fetch-dest")
                .is_some_and(|v| v == "font")
        {
            return;
        }
        self.fetch_resource(doc, req, handler, None);
    }
}
impl Resources {
    pub fn fetch_resource(
        &self,
        doc: usize,
        mut req: Request,
        handler: Box<dyn NetHandler>,
        image: Option<Arc<AtomicBool>>,
    ) {
        if req.url.scheme() == "data" {
            DataUriNetProvider::default().fetch(doc, req, handler);
            self.tracker.revision.fetch_add(1, Ordering::SeqCst);
            return;
        }
        let sheets = if let Some(owner) = self.sheets.as_ref().filter(|_| sheets::is_sheet(&req)) {
            let Some(load) = sheets::Load::begin(owner, &mut req.url) else {
                handler.error(req.url.to_string(), "cyclic stylesheet import".into());
                return;
            };
            Some(load)
        } else {
            None
        };
        self.tracker.pending.fetch_add(1, Ordering::SeqCst);
        if let Err(error) = self.tx.try_send(Job::Render(
            req,
            handler,
            self.tracker.clone(),
            image,
            sheets,
        )) {
            let job = match error {
                mpsc::TrySendError::Full(j) | mpsc::TrySendError::Disconnected(j) => j,
            };
            if let Job::Render(request, handler, _, _, _) = job {
                handler.error(request.url.to_string(), "resource limit".into());
            }
            self.tracker.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
