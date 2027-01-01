use blitz_traits::net::{DataUriNetProvider, NetHandler, NetProvider, Request};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use ureq::ResponseExt;
use ureq::tls::{PemItem, RootCerts, TlsConfig};
use url::Url;

#[derive(Clone)]
pub struct Client {
    web: ureq::Agent,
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
            .user_agent("ChromiumRust/0.3 (Linux; Blitz)")
            .build();
        Self { web: config.into() }
    }
    fn get(&self, url: &Url) -> Result<ureq::http::Response<ureq::Body>, String> {
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("HTTP 또는 HTTPS 주소만 허용됩니다.".into());
        }
        self.web.get(url.as_str()).call().map_err(|e| e.to_string())
    }
    pub fn page(&self, url: &Url) -> Result<(String, String), String> {
        let mut response = self.get(url)?;
        let dest = response.get_uri().to_string();
        let mime = response
            .body()
            .mime_type()
            .unwrap_or("text/html")
            .to_owned();
        let source = response
            .body_mut()
            .with_config()
            .limit(8_000_000)
            .read_to_string()
            .map_err(|e| e.to_string())?;
        if mime.starts_with("text/plain") || mime.starts_with("application/json") {
            return Ok((
                dest,
                format!(
                    "<pre style='white-space:pre-wrap'>{}</pre>",
                    crate::engine::escape(&source)
                ),
            ));
        }
        if !matches!(
            mime.as_str(),
            "text/html" | "application/xhtml+xml" | "image/svg+xml"
        ) {
            return Err(format!("지원하지 않는 형식입니다. {mime}"));
        }
        Ok((dest, source))
    }

    pub fn resources(&self) -> Arc<Resources> {
        let (tx, rx) = mpsc::sync_channel::<Job>(64);
        let rx = Arc::new(Mutex::new(rx));
        for _ in 0..4 {
            let agent = self.clone();
            let rx = rx.clone();
            std::thread::spawn(move || {
                loop {
                    let job = rx.lock().unwrap().recv();
                    let Ok(Job(request, handler, tracker)) = job else {
                        break;
                    };
                    let uri = request.url.to_string();
                    let result = agent.get(&request.url).and_then(|mut response| {
                        let dest = response.get_uri().to_string();
                        response
                            .body_mut()
                            .with_config()
                            .limit(5_000_000)
                            .read_to_vec()
                            .map(|bytes| (dest, bytes))
                            .map_err(|e| e.to_string())
                    });
                    match result {
                        Ok((dest, bytes)) => handler.bytes(dest, bytes.into()),
                        Err(e) => handler.error(uri, e),
                    }
                    tracker.pending.fetch_sub(1, Ordering::SeqCst);
                    tracker.revision.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        Arc::new(Resources {
            tx,
            tracker: Arc::default(),
        })
    }
}

#[derive(Default)]
pub struct Tracker {
    pub pending: AtomicUsize,
    pub revision: AtomicUsize,
}
struct Job(Request, Box<dyn NetHandler>, Arc<Tracker>);
pub struct Resources {
    tx: mpsc::SyncSender<Job>,
    pub tracker: Arc<Tracker>,
}
impl NetProvider for Resources {
    fn fetch(&self, doc: usize, req: Request, handler: Box<dyn NetHandler>) {
        if req.url.scheme() == "data" {
            DataUriNetProvider::default().fetch(doc, req, handler);
            self.tracker.revision.fetch_add(1, Ordering::SeqCst);
            return;
        }
        self.tracker.pending.fetch_add(1, Ordering::SeqCst);
        if let Err(error) = self.tx.try_send(Job(req, handler, self.tracker.clone())) {
            let Job(request, handler, _) = match error {
                mpsc::TrySendError::Full(j) | mpsc::TrySendError::Disconnected(j) => j,
            };
            handler.error(request.url.to_string(), "resource limit".into());
            self.tracker.pending.fetch_sub(1, Ordering::SeqCst);
        }
    }
}
