// Window.fetch IPC boundary. The document URL is owned by the browser.
// Validate each redirect before opening a connection, including after a
// same-origin first hop. Never use the navigation agent's cookie jar.
use super::cors::{Cors, Mode, NoCors};
use crate::blink::integrity;
use base64::prelude::{BASE64_STANDARD, Engine as _};
use serde_json::{Value, json};
use std::{io::Read, sync::mpsc::SyncSender};
use ureq::http::{HeaderMap, HeaderName, HeaderValue, Request};
use url::Url;

enum Filter {
    SameOrigin,
    Cors { policy: Cors, active: bool },
    NoCors(NoCors),
}
impl Filter {
    fn cors(&self) -> Option<&Cors> {
        match self {
            Self::Cors {
                policy,
                active: true,
            } => Some(policy),
            _ => None,
        }
    }

    fn cors_request(document: &Url, target: &Url, credentials: &str) -> Option<Self> {
        Some(Self::Cors {
            policy: Cors::new(document, credentials)?,
            active: document.origin() != target.origin(),
        })
    }

    fn redirect(&mut self, current: &Url, location: &str, integrity: &str) -> Option<Url> {
        if matches!(self, Self::SameOrigin) {
            return checked(current, location);
        }
        let next = target(current, location, true)?;
        match self {
            Self::NoCors(state) => state.redirect(current, &next, integrity)?,
            Self::Cors { active, policy } if current.origin() != next.origin() => {
                // CorsURLLoader::{CheckTainted,SetCorsFlagIfNeeded}. Once the
                // flag is set another origin change permanently taints the
                // initiator, even if it returns to the document's origin.
                if *active {
                    policy.origin = String::from("null");
                }
                *active = true;
            }
            _ => (),
        }
        Some(next)
    }
}

pub struct Fetch {
    referrer: super::referrer::Referrer,
    filter: Filter,
    cache: Mode,
    url: Url,
    method: String,
    headers: HeaderMap,
    integrity: String,
    redirect: String,
    body: Option<Vec<u8>>,
    pub(super) keepalive_bytes: usize,
}

fn allowed_port(port: u16) -> bool {
    // net/base/port_util.cc kRestrictedPorts, no enterprise overrides.
    ![
        0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95,
        101, 102, 103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179,
        389, 427, 465, 512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601,
        636, 989, 990, 993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 5060, 5061, 6000, 6566, 6665,
        6666, 6667, 6668, 6669, 6697, 10080,
    ]
    .contains(&port)
}

fn checked(origin: &Url, raw: &str) -> Option<Url> {
    target(origin, raw, false)
}

pub(super) fn target(origin: &Url, raw: &str, allow_cross_origin: bool) -> Option<Url> {
    if raw.len() > 65536 {
        return None;
    }
    let mut url = origin.join(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(origin.scheme(), "http" | "https")
        || (url.origin() != origin.origin()
            && !(allow_cross_origin && Cors::reachable(origin, &url)))
        || !url.username().is_empty()
        || url.password().is_some()
        || !allowed_port(url.port_or_known_default()?)
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

// net/url_request/redirect_info.cc and redirect_util.cc. Drop the
// body headers only when the method actually changes (e.g. not GET -> GET).
fn redirect_method(method: &str, status: u16) -> &str {
    match (status, method) {
        (303, "HEAD") => method,
        (303, _) | (301 | 302, "POST") => "GET",
        _ => method,
    }
}

impl Fetch {
    pub fn parse(origin: &Url, frame: &Value, policy: super::Policy) -> Option<Self> {
        let mode = frame["mode"].as_str().unwrap_or("same-origin");
        let url = target(
            origin,
            frame["url"].as_str()?,
            matches!(mode, "cors" | "no-cors"),
        )?;
        let cache = match frame.get("cache") {
            Some(value) => Mode::parse(value.as_str()?)?,
            None => Mode::Normal,
        };
        let method = frame["method"].as_str()?;
        let redirect = frame["redirect"].as_str()?;
        let integrity = frame["integrity"].as_str()?;
        // The worker is not trusted to enforce the Request constructor's
        // token and forbidden-method checks, or to supply Content-Length.
        ureq::http::Method::from_bytes(method.as_bytes()).ok()?;
        if matches!(
            method.to_ascii_uppercase().as_str(),
            "CONNECT" | "TRACE" | "TRACK" | "PRI"
        ) || method.len() > 64
            || !matches!(redirect, "follow" | "manual" | "error")
            || !integrity::supported(integrity)
            || integrity.len() > 8192
        {
            return None;
        }
        let body = match frame.get("body") {
            None => None,
            Some(v) => {
                let raw = v.as_str()?;
                if method.eq_ignore_ascii_case("GET")
                    || method.eq_ignore_ascii_case("HEAD")
                    || raw.len() > 5_333_336
                {
                    return None;
                }
                let bytes = BASE64_STANDARD.decode(raw).ok()?;
                if bytes.len() > 4_000_000 {
                    return None;
                }
                Some(bytes)
            }
        };
        let keepalive_bytes = if frame["keepalive"] == true {
            body.as_ref().map_or(0, Vec::len)
        } else {
            0
        };
        let mut headers = HeaderMap::new();
        let mut remaining = 32768usize;
        for pair in frame["headers"].as_array()? {
            let name = pair[0].as_str()?;
            let value = pair[1].as_str()?;
            remaining = remaining.checked_sub(name.len() + value.len() + 4)?;
            if !matches!(
                name,
                "*" | "authorization"
                    | "accept"
                    | "accept-language"
                    | "content-language"
                    | "content-type"
                    | "content-location"
                    | "content-encoding"
                    | "range"
                    | "if-none-match"
                    | "if-modified-since"
                    | "cache-control"
            ) && !name.starts_with("x-")
            {
                return None;
            }
            if name != name.to_ascii_lowercase()
                || matches!(
                    name,
                    "x-http-method" | "x-http-method-override" | "x-method-override"
                )
                || headers.contains_key(name)
            {
                return None;
            }
            let bytes = value
                .chars()
                .map(|c| u8::try_from(c as u32))
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            headers.append(
                HeaderName::from_bytes(name.as_bytes()).ok()?,
                HeaderValue::from_bytes(&bytes).ok()?,
            );
        }
        let filter = match mode {
            "no-cors" => Filter::NoCors(NoCors::new(
                origin, &url, method, redirect, integrity, &headers,
            )?),
            "cors" => Filter::cors_request(origin, &url, frame["credentials"].as_str()?)?,
            "same-origin" => Filter::SameOrigin,
            _ => return None,
        };
        headers
            .entry("accept")
            .or_insert(HeaderValue::from_static("*/*"));
        headers
            .entry("accept-language")
            .or_insert(HeaderValue::from_static("ko-KR,ko;q=0.9,en;q=0.8"));
        Some(Self {
            referrer: super::referrer::Referrer::new(origin, frame, policy, &url)?,
            filter,
            cache,
            url,
            method: method.into(),
            headers,
            integrity: integrity.into(),
            redirect: redirect.into(),
            body,
            keepalive_bytes,
        })
    }

    pub(super) fn load(
        mut self,
        client: &super::Client,
        owner: &std::sync::Weak<()>,
        sender: &SyncSender<Option<Value>>,
    ) -> Option<Value> {
        // URLRequest::kMaxRedirects
        for hop in 0..=20 {
            if owner.strong_count() == 0 {
                return None;
            }
            if let Some(cors) = self.filter.cors() {
                cors.preflight(
                    client,
                    &self.url,
                    &self.method,
                    &self.headers,
                    self.cache,
                    self.referrer.value(),
                )?;
                if owner.strong_count() == 0 {
                    return None;
                }
            }
            let agent = ureq::Agent::new_with_config(client.web.config().clone());
            let mut request = Request::builder()
                .uri(self.url.as_str())
                .method(self.method.as_str())
                .body(())
                .ok()?;
            *request.headers_mut() = self.headers.clone();
            if let Some(value) = self.referrer.value() {
                request.headers_mut().insert("referer", value.parse().ok()?);
            }
            if self.body.is_none() && matches!(self.method.as_str(), "POST" | "PUT") {
                request
                    .headers_mut()
                    .insert("content-length", HeaderValue::from_static("0"));
            }
            if let Some(cors) = self.filter.cors() {
                request
                    .headers_mut()
                    .insert("origin", cors.origin.parse().ok()?);
            } else if !matches!(self.method.as_str(), "GET" | "HEAD") {
                let origin = match &self.filter {
                    Filter::NoCors(state) => state.origin(),
                    _ => self.url.origin().ascii_serialization(),
                };
                request.headers_mut().insert("origin", origin.parse().ok()?);
            }
            let request = agent
                .configure_request(request)
                .allow_non_standard_methods(true)
                .max_redirects(0)
                .http_status_as_error(false)
                .build();
            let mut response = match self.body.as_deref() {
                Some(bytes) => agent.run(request.map(|_| bytes)),
                None => agent.run(request),
            }
            .ok()?;
            if owner.strong_count() == 0 {
                return None;
            }
            match &self.filter {
                Filter::Cors {
                    policy,
                    active: true,
                } => policy.check(response.headers())?,
                Filter::NoCors(state) => state.check(&self.url, response.headers())?,
                _ => (),
            }
            let code = response.status();
            if matches!(code.as_u16(), 301 | 302 | 303 | 307 | 308)
                && let Some(location) = response.headers().get("location")
            {
                match self.redirect.as_str() {
                    "manual" if self.integrity.is_empty() => {
                        return Some(
                            json!({"type":"opaqueredirect","url":self.url.as_str(),"redirected":false,"status":0,"statusText":"","headers":[],"body":null}),
                        );
                    }
                    "follow" => (),
                    _ => return None,
                }
                let location = location.to_str().ok()?;
                let destination = self.filter.redirect(&self.url, location, &self.integrity)?;
                // Blink ResourceLoader strips credentials before the next
                // preflight is built. Do not restore them on a return hop.
                if destination.origin() != self.url.origin() {
                    self.headers.remove("authorization");
                }
                self.referrer.redirect(response.headers(), &destination);
                self.url = destination;
                let next = redirect_method(&self.method, code.as_u16());
                if next != self.method {
                    self.method = next.into();
                    self.body = None;
                    for name in [
                        "content-type",
                        "content-language",
                        "content-encoding",
                        "content-location",
                    ] {
                        self.headers.remove(name);
                    }
                }
                continue;
            }
            if code.is_informational() {
                return None;
            }
            // FetchResponseData::CreateOpaqueFilteredResponse. No internal
            // URL, status, headers, body, or streaming handle crosses IPC.
            if let Filter::NoCors(state) = &self.filter
                && state.opaque(&self.url)
            {
                return Some(
                    json!({"type":"opaque","url":"","redirected":false,"status":0,"statusText":"","headers":[],"body":null}),
                );
            }
            let exposed = self
                .filter
                .cors()
                .map(|cors| cors.exposed(response.headers()));
            let fields: Vec<_> = response
                .headers()
                .iter()
                .filter(|(k, _)| exposed.as_ref().is_none_or(|list| list.allows(k)))
                .filter(|(k, _)| !matches!(k.as_str(), "set-cookie" | "set-cookie2"))
                .map(|(k, v)| {
                    (
                        k.to_string(),
                        v.as_bytes()
                            .iter()
                            .copied()
                            .map(char::from)
                            .collect::<String>(),
                    )
                })
                .collect();
            let mut headers = json!({"type":if exposed.is_some(){"cors"}else{"basic"},"url":self.url.as_str(),"redirected":hop!=0,"status":code.as_u16(),"statusText":code.canonical_reason().unwrap_or(""),"headers":fields,"body":null});
            if self.method == "HEAD" || matches!(code.as_u16(), 204 | 205 | 304) {
                if !self.integrity.is_empty() {
                    return None;
                }
                return Some(headers);
            }
            // FetchManager holds integrity-protected responses back until
            // the complete decoded representation has passed verification.
            if !self.integrity.is_empty() {
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(4_000_000)
                    .read_to_vec()
                    .ok()?;
                if !integrity::verify(&self.integrity, &bytes) {
                    return None;
                }
                headers["body"] = Value::String(BASE64_STANDARD.encode(bytes));
                return Some(headers);
            }
            // Hand off headers first. A failure after this point errors the
            // ReadableStream, not the already fulfilled fetch promise.
            headers["stream"] = json!(true);
            sender.send(Some(headers)).ok()?;
            let mut reader = response.body_mut().as_reader();
            let mut buffer = vec![0; 65536];
            let mut remaining = 4_000_000usize;
            while owner.strong_count() != 0 {
                let n = reader.read(&mut buffer).ok()?;
                if n == 0 {
                    return Some(json!({"done":true}));
                }
                remaining = remaining.checked_sub(n)?;
                let chunk = BASE64_STANDARD.encode(&buffer[..n]);
                sender.send(Some(json!({"chunk":chunk}))).ok()?;
            }
            return None;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn host_checks_every_target_and_header() {
        let doc = Url::parse("https://example.test/").unwrap();
        for bad in [
            "http://example.test",
            "//example.test:333",
            "//other.test",
            "https://a:b@example.test",
            "file:///tmp",
            "blob:https://example.test/test",
            "data:,ok",
        ] {
            assert!(checked(&doc, bad).is_none(), "{bad}");
        }
        assert!(checked(&Url::parse("http://example.test:22/").unwrap(), "/").is_none());
        assert_eq!(
            checked(&doc, "/hello#secret").unwrap().as_str(),
            "https://example.test/hello"
        );
        for name in [
            "x-http-method-override",
            "cookie",
            "Host",
            "content-length",
            "proxy-authorization",
            "sec-fetch-site",
            "connection",
            "transfer-encoding",
        ] {
            let frame = json!({"method":"GET","url":"/","redirect":"follow","headers":[[name,"x"]],"integrity":""});
            assert!(Fetch::parse(&doc, &frame, Default::default()).is_none());
        }
    }
    #[test]
    fn host_limits_cross_origin_targets() {
        let doc = Url::parse("https://example.org/").unwrap();
        let mut frame = json!({"method":"GET","url":"https://example.org:444/","mode":"cors","credentials":"same-origin","redirect":"follow","headers":[],"integrity":""});
        assert!(
            Fetch::parse(&doc, &frame, Default::default())
                .unwrap()
                .filter
                .cors()
                .is_some()
        );
        for mode in ["same-origin", "navigate"] {
            frame["mode"] = json!(mode);
            assert!(Fetch::parse(&doc, &frame, Default::default()).is_none());
        }
        frame["mode"] = json!("cors");
        for url in [
            "http://example.org:444/",
            "https://example.org:25",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://other.org",
            "https://foo@example.org:444/",
        ] {
            frame["url"] = json!(url);
            assert!(
                Fetch::parse(&doc, &frame, Default::default()).is_none(),
                "{url}"
            );
        }
    }
    #[test]
    fn worker_cannot_supply_invalid_uploads() {
        let doc = Url::parse("https://example.test/").unwrap();
        let mut frame = json!({"method":"POST","url":"/","redirect":"follow","headers":[],"integrity":"","body":"AP8="});
        assert_eq!(
            Fetch::parse(&doc, &frame, Default::default())
                .unwrap()
                .body
                .unwrap(),
            [0, 255]
        );
        for method in [
            "GET",
            "Head",
            "CONNECT",
            "Trace",
            "TRACK",
            "PRI",
            "BAD METHOD",
            "",
        ] {
            frame["method"] = json!(method);
            assert!(
                Fetch::parse(&doc, &frame, Default::default()).is_none(),
                "{method}"
            );
        }
        frame["method"] = json!("PUT");
        for data in [
            "%",
            "not base64",
            &BASE64_STANDARD.encode(vec![0; 4_000_001]),
        ] {
            frame["body"] = json!(data);
            assert!(Fetch::parse(&doc, &frame, Default::default()).is_none());
        }
    }
    #[test]
    #[ignore = "run upstream/compare-opaque.sh"]
    fn chromium_cors_chains() {
        let data = std::fs::read_to_string(std::env::var("CHROMIUM_OPAQUE").unwrap()).unwrap();
        let urls = [
            "http://localhost/",
            "http://localhost:8888/",
            "http://127.0.0.1/",
            "http://127.0.0.1:9999/",
        ]
        .map(|s| Url::parse(s).unwrap());
        assert_eq!(data.lines().count(), 1024);
        let document = &urls[0];
        let origin = document.origin().ascii_serialization();
        for line in data.lines() {
            assert_eq!(line.len(), 20);
            let mut current = document.clone();
            let mut state = Filter::cors_request(document, document, "same-origin").unwrap();
            for (i, step) in line.as_bytes().as_chunks::<4>().0.iter().enumerate() {
                let next = &urls[usize::from(step[0] - b'0')];
                if i == 0 {
                    current = next.clone();
                    state = Filter::cors_request(document, next, "same-origin").unwrap();
                } else {
                    current = state.redirect(&current, next.as_str(), "").unwrap();
                }
                let expected = if step[1] == b'1' {
                    "null"
                } else {
                    origin.as_str()
                };
                assert_eq!(
                    state.cors().map(|c| c.origin.as_str()),
                    (step[3] == b'1').then_some(expected),
                    "{line} hop {i}"
                );
            }
        }
        eprintln!("Chromium matched 5120 CORS flag and origin decisions");
    }
    #[test]
    #[ignore = "run upstream/compare-redirect.sh"]
    fn chromium_redirects() {
        let text = std::fs::read_to_string(std::env::var("CHROMIUM_REDIRECTS").unwrap()).unwrap();
        assert_eq!(text.lines().count(), 5000);
        for line in text.lines() {
            let mut columns = line.split_ascii_whitespace();
            let method = columns.next().unwrap();
            let code = columns.next().unwrap().parse().unwrap();
            assert_eq!(
                redirect_method(method, code),
                columns.next().unwrap(),
                "{line}"
            );
        }
        eprintln!("Chromium matched 5000 redirect method decisions");
    }
    #[test]
    #[ignore = "run upstream/compare-ports.sh"]
    fn chromium_ports() {
        let bytes = std::fs::read(std::env::var("CHROMIUM_PORTS").unwrap()).unwrap();
        assert_eq!(bytes.len(), 65536);
        for port in 0..=u16::MAX {
            assert_eq!(bytes[port as usize], allowed_port(port) as u8, "{port}");
        }
    }
}
