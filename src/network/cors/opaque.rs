// CorsURLLoader::CheckTainted and CrossOriginResourcePolicy::IsBlocked.
// Only the initiating document and current destination participate in CORP.
// Redirect taint independently controls whether a response may be read.
use super::{safelist, single};
use ureq::http::HeaderMap;
use url::{Host, Url};

pub(in crate::network) struct NoCors {
    document: Url,
    tainted: bool,
}

impl NoCors {
    pub fn new(
        document: &Url,
        url: &Url,
        method: &str,
        redirect: &str,
        integrity: &str,
        headers: &HeaderMap,
    ) -> Option<Self> {
        // Recheck the request-no-cors guard at the IPC boundary. Range is
        // privileged and cannot be supplied by a Window script in this mode.
        if !safelist::simple_method(method)
            || headers.iter().any(|(name, value)| {
                let bytes = value.as_bytes();
                bytes.len() > 128
                    || !safelist::no_cors(
                        name.as_str(),
                        &bytes.iter().copied().map(char::from).collect::<String>(),
                    )
            })
            || (document.origin() != url.origin()
                && (redirect != "follow" || !integrity.is_empty()))
        {
            return None;
        }
        Some(Self {
            document: document.clone(),
            tainted: false,
        })
    }

    pub fn origin(&self) -> String {
        if self.tainted {
            "null".into()
        } else {
            self.document.origin().ascii_serialization()
        }
    }

    pub fn opaque(&self, url: &Url) -> bool {
        self.tainted || self.document.origin() != url.origin()
    }

    pub fn redirect(&mut self, current: &Url, next: &Url, integrity: &str) -> Option<()> {
        if current.origin() != next.origin() && current.origin() != self.document.origin() {
            self.tainted = true;
        }
        (integrity.is_empty() || !self.opaque(next)).then_some(())
    }

    pub fn check(&self, url: &Url, headers: &HeaderMap) -> Option<()> {
        if self.document.origin() == url.origin() {
            return Some(());
        }
        match single(headers, "cross-origin-resource-policy") {
            Some("same-origin") => None,
            Some("same-site") => same_site(&self.document, url).then_some(()),
            // The header's tokens are case-sensitive. Invalid and combined
            // values provide no policy in the absence of COEP and DIP.
            _ => Some(()),
        }
    }
}

fn same_site(doc: &Url, url: &Url) -> bool {
    // Reachable cross-host pairs are limited to loopback aliases. Different
    // registrable-domain subdomains are not supported by this transport.
    matches!(doc.host(), Some(Host::Domain(_)))
        && doc.host() == url.host()
        && (doc.scheme() == "https" || url.scheme() != "https")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_guard_checks_untrusted_no_cors_fields() {
        let doc = Url::parse("http://example.test/").unwrap();
        let url = Url::parse("https://example.test/").unwrap();
        let valid = |method, redirect, integrity, h: &HeaderMap| {
            NoCors::new(&doc, &url, method, redirect, integrity, h).is_some()
        };
        let empty = HeaderMap::new();
        assert!(valid("GET", "follow", "", &empty));
        assert!(!valid("DELETE", "follow", "", &empty));
        assert!(!valid("GET", "manual", "", &empty));
        assert!(!valid("HEAD", "error", "", &empty));
        assert!(!valid("GET", "follow", "sha256-YQ==", &empty));
        for (name, value) in [
            ("range", "bytes=3-4"),
            ("x-test", "1"),
            ("authorization", "123"),
            ("content-type", "application/json"),
            ("accept", "a:b"),
        ] {
            let mut h = HeaderMap::new();
            h.insert(name, value.parse().unwrap());
            assert!(!valid("POST", "follow", "", &h), "{name}");
        }
    }
    #[test]
    #[ignore = "run upstream/compare-opaque.sh"]
    fn chromium_opaque() {
        let cases = std::fs::read_to_string(std::env::var("CHROMIUM_OPAQUE").unwrap()).unwrap();
        let urls = [
            "http://localhost/",
            "http://localhost:8888/",
            "http://127.0.0.1/",
            "http://127.0.0.1:9999/",
        ]
        .map(|s| Url::parse(s).unwrap());
        assert_eq!(cases.lines().count(), 1024);
        for line in cases.lines() {
            assert_eq!(line.len(), 15);
            let mut state =
                NoCors::new(&urls[0], &urls[0], "GET", "follow", "", &HeaderMap::new()).unwrap();
            let mut prev = None;
            for step in line.as_bytes().as_chunks::<3>().0 {
                let next = &urls[usize::from(step[0] - b'0')];
                if let Some(current) = prev {
                    state.redirect(current, next, "").unwrap();
                }
                assert_eq!(state.origin() == "null", step[1] == b'1', "{line}");
                assert_eq!(state.opaque(next), step[2] == b'1', "{line}");
                prev = Some(next);
            }
        }
        eprintln!("Chromium matched 5120 no-cors origin and response decisions");
    }
}
