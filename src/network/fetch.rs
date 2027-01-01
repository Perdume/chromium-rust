// Window.fetch IPC boundary. The document URL is owned by the browser.
// Validate each redirect before opening a connection, including after a
// same-origin first hop. Never use the navigation agent's cookie jar.
use crate::blink::integrity;
use base64::prelude::{BASE64_STANDARD, Engine as _};
use serde_json::{Value, json};
use ureq::http::{HeaderMap, HeaderName, HeaderValue, Request};
use url::Url;

pub struct Fetch {
    url: Url,
    method: String,
    headers: HeaderMap,
    integrity: String,
    redirect: String,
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
    if raw.len() > 65536 {
        return None;
    }
    let mut url = origin.join(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(origin.scheme(), "http" | "https")
        || url.origin() != origin.origin()
        || !url.username().is_empty()
        || url.password().is_some()
        || !allowed_port(url.port_or_known_default()?)
    {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

impl Fetch {
    pub fn parse(origin: &Url, frame: &Value) -> Option<Self> {
        let url = checked(origin, frame["url"].as_str()?)?;
        let method = frame["method"].as_str()?;
        let redirect = frame["redirect"].as_str()?;
        let integrity = frame["integrity"].as_str()?;
        if !matches!(method, "GET" | "HEAD" | "POST" | "OPTIONS")
            || !matches!(redirect, "follow" | "manual" | "error")
            || !integrity::supported(integrity)
            || integrity.len() > 8192
        {
            return None;
        }
        let mut headers = HeaderMap::new();
        let mut remaining = 32768usize;
        for pair in frame["headers"].as_array()? {
            let name = pair[0].as_str()?;
            let value = pair[1].as_str()?;
            remaining = remaining.checked_sub(name.len() + value.len() + 4)?;
            if !matches!(
                name,
                "accept"
                    | "accept-language"
                    | "content-language"
                    | "content-type"
                    | "range"
                    | "if-none-match"
                    | "if-modified-since"
                    | "cache-control"
            ) {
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
        headers
            .entry("accept")
            .or_insert(HeaderValue::from_static("*/*"));
        headers
            .entry("accept-language")
            .or_insert(HeaderValue::from_static("ko-KR,ko;q=0.9,en;q=0.8"));
        Some(Self {
            url,
            method: method.into(),
            headers,
            integrity: integrity.into(),
            redirect: redirect.into(),
        })
    }

    pub(super) fn load(
        mut self,
        client: &super::Client,
        owner: &std::sync::Weak<()>,
    ) -> Option<Value> {
        for hop in 0..=6 {
            if owner.strong_count() == 0 {
                return None;
            }
            let agent = ureq::Agent::new_with_config(client.web.config().clone());
            let mut request = Request::builder()
                .uri(self.url.as_str())
                .method(self.method.as_str())
                .body(())
                .ok()?;
            *request.headers_mut() = self.headers.clone();
            if !matches!(self.method.as_str(), "GET" | "HEAD") {
                request.headers_mut().insert(
                    "origin",
                    self.url.origin().ascii_serialization().parse().ok()?,
                );
            }
            let request = agent
                .configure_request(request)
                .max_redirects(0)
                .http_status_as_error(false)
                .build();
            let mut response = agent.run(request).ok()?;
            if owner.strong_count() == 0 {
                return None;
            }
            let code = response.status();
            if matches!(code.as_u16(), 301 | 302 | 303 | 307 | 308)
                && let Some(location) = response.headers().get("location")
            {
                match self.redirect.as_str() {
                    "manual" if self.integrity.is_empty() => {
                        return Some(
                            json!({"url":self.url.as_str(),"redirected":false,"status":0,"statusText":"","headers":[],"body":null}),
                        );
                    }
                    "follow" => (),
                    _ => return None,
                }
                self.url = checked(&self.url, location.to_str().ok()?)?;
                if (matches!(code.as_u16(), 301 | 302) && self.method == "POST")
                    || (code.as_u16() == 303 && self.method != "HEAD")
                {
                    self.method = "GET".into();
                    self.headers.remove("content-type");
                    self.headers.remove("content-language");
                }
                continue;
            }
            if code.is_informational() {
                return None;
            }
            let fields: Vec<_> = response
                .headers()
                .iter()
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
            let body = if self.method == "HEAD" || matches!(code.as_u16(), 204 | 205 | 304) {
                if !self.integrity.is_empty() {
                    return None;
                }
                None
            } else {
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(4_000_000)
                    .read_to_vec()
                    .ok()?;
                if !integrity::verify(&self.integrity, &bytes) {
                    return None;
                }
                Some(BASE64_STANDARD.encode(bytes))
            };
            return Some(
                json!({"url":self.url.as_str(),"redirected":hop!=0,"status":code.as_u16(),"statusText":code.canonical_reason().unwrap_or(""),"headers":fields,"body":body}),
            );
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
            "authorization",
            "cookie",
            "Host",
            "content-length",
            "proxy-authorization",
            "sec-fetch-site",
            "connection",
            "transfer-encoding",
        ] {
            let frame = json!({"method":"GET","url":"/","redirect":"follow","headers":[[name,"x"]],"integrity":""});
            assert!(Fetch::parse(&doc, &frame).is_none());
        }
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
