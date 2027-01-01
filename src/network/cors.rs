// services/network/{public/cpp/cors/cors,cors/preflight_controller,
// cors/preflight_result}.cc. Only the host can authorize a network hop.
mod cache;
mod opaque;
pub(super) use cache::{Cache, Mode};
pub(super) use opaque::NoCors;
use std::time::Instant;
#[path = "../../script/src/fetch/safelist.rs"]
mod safelist;
use std::collections::HashSet;
use ureq::http::{HeaderMap, HeaderName, Request};
use url::Url;

// CorsURLLoader::{CheckTainted,SetCorsFlagIfNeeded}. Only the original
// document origin can initiate a chain. A second change after the CORS
// flag is set permanently taints the origin, including on a return hop.
pub(super) struct Chain {
    pub policy: Cors,
    pub active: bool,
}
impl Chain {
    pub fn new(document: &Url, target: &Url, mode: &str) -> Option<Self> {
        Some(Self {
            policy: Cors::new(document, mode)?,
            active: document.origin() != target.origin(),
        })
    }
    pub fn follow(&mut self, current: &Url, next: &Url) {
        if current.origin() != next.origin() {
            if self.active {
                self.policy.origin = String::from("null");
            }
            self.active = true;
        }
    }
    pub fn check(&self, headers: &HeaderMap) -> Option<()> {
        if self.active {
            self.policy.check(headers)?;
        }
        Some(())
    }
}

pub(super) struct Cors {
    pub origin: String,
    include: bool,
}

fn single<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let v = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(v)
}

// A malformed token invalidates the entire list. Token case is significant
// for methods but not for header names.
fn tokens(headers: &HeaderMap, name: &str, lower: bool) -> Option<HashSet<String>> {
    let mut result = HashSet::new();
    for value in headers.get_all(name) {
        for word in value
            .to_str()
            .ok()?
            .split(',')
            .map(|s| s.trim_matches([' ', '\t']))
            .filter(|s| !s.is_empty())
        {
            HeaderName::from_bytes(word.as_bytes()).ok()?;
            result.insert(if lower {
                word.to_ascii_lowercase()
            } else {
                word.into()
            });
        }
    }
    Some(result)
}

fn simple_range(s: &str) -> bool {
    fn number(s: &str) -> Option<i64> {
        if !s.as_bytes().iter().all(u8::is_ascii_digit) {
            return None;
        }
        s.parse().ok().filter(|&n| n < i64::MAX)
    }
    let Some((first, last)) = s.strip_prefix("bytes=").and_then(|s| s.split_once('-')) else {
        return false;
    };
    first.len() + last.len() <= 121
        && number(first).is_some_and(|n| last.is_empty() || number(last).is_some_and(|m| n <= m))
}

fn unsafe_names(headers: &HeaderMap) -> Vec<&str> {
    let mut result = Vec::new();
    for (name, value) in headers {
        let name = name.as_str();
        let safe = if value.as_bytes().len() > 128 {
            false
        } else if name == "range" {
            value.to_str().is_ok_and(simple_range)
        } else {
            safelist::no_cors(
                name,
                &value
                    .as_bytes()
                    .iter()
                    .copied()
                    .map(char::from)
                    .collect::<String>(),
            )
        };
        if !safe {
            result.push(name);
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}

pub(super) struct Exposed {
    wildcard: bool,
    names: HashSet<String>,
}
impl Exposed {
    pub fn allows(&self, name: &HeaderName) -> bool {
        self.wildcard
            || self.names.contains(name.as_str())
            || matches!(
                name.as_str(),
                "cache-control"
                    | "content-language"
                    | "content-length"
                    | "content-type"
                    | "expires"
                    | "last-modified"
                    | "pragma"
            )
    }
}

impl Cors {
    pub fn reachable(doc: &Url, url: &Url) -> bool {
        // Until address-space checks exist, keep cross-host traffic local.
        let local = |url: &Url| matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        (doc.scheme() == url.scheme() || doc.scheme() == "http" && url.scheme() == "https")
            && (doc.host() == url.host() || local(doc) && local(url))
    }

    pub fn new(doc: &Url, mode: &str) -> Option<Self> {
        let include = match mode {
            "include" => true,
            "omit" | "same-origin" => false,
            _ => return None,
        };
        Some(Self {
            origin: doc.origin().ascii_serialization(),
            include,
        })
    }

    pub fn check(&self, headers: &HeaderMap) -> Option<()> {
        let allowed = single(headers, "access-control-allow-origin")?;
        if allowed == "*" && !self.include {
            return Some(());
        }
        if allowed != self.origin
            || self.include && single(headers, "access-control-allow-credentials") != Some("true")
        {
            return None;
        }
        Some(())
    }

    pub fn exposed(&self, headers: &HeaderMap) -> Exposed {
        let names = tokens(headers, "access-control-expose-headers", true).unwrap_or_default();
        Exposed {
            wildcard: !self.include && names.contains("*"),
            names,
        }
    }

    pub fn preflight(
        &self,
        client: &super::Client,
        url: &Url,
        method: &str,
        headers: &HeaderMap,
        mode: Mode,
        referer: Option<&str>,
    ) -> Option<()> {
        let names = unsafe_names(headers);
        if safelist::simple_method(method) && names.is_empty() {
            return Some(());
        }
        // Chromium enables kCorsPreflightCacheKeyTaintedOrigin. A null
        // redirect origin neither consumes nor creates a stored grant.
        let key = if mode == Mode::Disabled || self.origin == "null" {
            None
        } else {
            cache::Key::new(self, url)
        };
        // Release the lock before any network operation. Contemporaneous
        // requests may independently preflight the same URL.
        if mode == Mode::Normal
            && let Some(key) = &key
            && let Ok(mut cache) = client.preflights.lock()
            && cache.permits(key, self, method, &names, Instant::now())
        {
            return Some(());
        }
        let mut req = Request::builder()
            .uri(url.as_str())
            .method("OPTIONS")
            .header("origin", &self.origin)
            .header("accept", "*/*")
            .header("access-control-request-method", method);
        if let Some(value) = referer {
            req = req.header("referer", value);
        }
        if !names.is_empty() {
            req = req.header("access-control-request-headers", names.join(","));
        }
        // No cookies, request body or author header values on OPTIONS.
        let agent = ureq::Agent::new_with_config(client.web.config().clone());
        let req = agent
            .configure_request(req.body(()).ok()?)
            .max_redirects(0)
            .http_status_as_error(false)
            .build();
        let response = agent.run(req).ok()?;
        if !response.status().is_success() {
            return None;
        }
        let h = response.headers();
        self.check(h)?;
        let result = cache::Permission::parse(self, h, Instant::now())?;
        if !result.allows(self, method, &names) {
            return None;
        }
        if let Some(key) = key
            && let Ok(mut cache) = client.preflights.lock()
        {
            cache.insert(key, result);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "run upstream/compare-cors.sh"]
    fn chromium_cors() {
        let cases = std::fs::read_to_string(std::env::var("CHROMIUM_CORS").unwrap()).unwrap();
        assert_eq!(cases.lines().count(), 360);
        for line in cases.lines() {
            let fields: Vec<_> = line.split('\t').collect();
            let cors = Cors::new(
                &Url::parse(fields[0]).unwrap(),
                if fields[3] == "1" { "include" } else { "omit" },
            )
            .unwrap();
            let mut h = HeaderMap::new();
            for (name, value) in [
                ("access-control-allow-origin", fields[1]),
                ("access-control-allow-credentials", fields[2]),
            ] {
                if value != "-" {
                    h.insert(name, value.parse().unwrap());
                }
            }
            assert_eq!(cors.check(&h).is_some(), fields[4] == "1", "{line}");
        }
        eprintln!("Chromium CheckAccess matched 360 HTTP(S) decisions");
    }

    #[test]
    fn safelisted_request_values() {
        for s in ["bytes=0-", "bytes=01-2", "bytes=4-4"] {
            assert!(simple_range(s))
        }
        for s in [
            "Bytes=1-2",
            "bytes=-1",
            "bytes=+1-2",
            "bytes=2-1",
            "bytes=0-1,2-3",
            "bytes=9223372036854775807-",
        ] {
            assert!(!simple_range(s))
        }
        let mut h = HeaderMap::new();
        for (k, v) in [
            ("range", "bytes=5-"),
            ("x-z", "1"),
            ("content-type", "application/json"),
            ("x-a", "2"),
            ("accept", "a:b"),
            ("accept-language", "en-US"),
        ] {
            h.insert(k, v.parse().unwrap());
        }
        assert_eq!(unsafe_names(&h), ["accept", "content-type", "x-a", "x-z"]);
    }

    #[test]
    fn malformed_exposure_drops_list() {
        let mut h = HeaderMap::new();
        h.insert(
            "access-control-expose-headers",
            "*, X-A, bad name".parse().unwrap(),
        );
        let c = Cors {
            origin: "https://a.test".into(),
            include: false,
        };
        let visible = c.exposed(&h);
        assert!(visible.allows(&HeaderName::from_static("content-length")));
        assert!(!visible.allows(&HeaderName::from_static("x-a")));
    }
}
