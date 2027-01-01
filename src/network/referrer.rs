// Blink SecurityPolicy::GenerateReferrer and net::URLRequestJob::ComputeReferrerForPolicy.
// The browser owns the document URL. Each hop retains only the information
// sent with that hop, even when a later redirect sets a more permissive policy.
use serde_json::Value;
use ureq::http::HeaderMap;
use url::Url;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    NoReferrerWhenDowngrade,
    #[default]
    StrictOriginWhenCrossOrigin,
    OriginWhenCrossOrigin,
    UnsafeUrl,
    Origin,
    SameOrigin,
    StrictOrigin,
    NoReferrer,
}
impl Policy {
    pub(super) fn parse(token: &str) -> Option<Self> {
        Some(match token.to_ascii_lowercase().as_str() {
            "no-referrer-when-downgrade" => Self::NoReferrerWhenDowngrade,
            "strict-origin-when-cross-origin" => Self::StrictOriginWhenCrossOrigin,
            "origin-when-cross-origin" => Self::OriginWhenCrossOrigin,
            "unsafe-url" => Self::UnsafeUrl,
            "origin" => Self::Origin,
            "same-origin" => Self::SameOrigin,
            "strict-origin" => Self::StrictOrigin,
            "no-referrer" => Self::NoReferrer,
            _ => return None,
        })
    }
    pub fn meta(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "never" | "none" => Some(Self::NoReferrer),
            "always" => Some(Self::UnsafeUrl),
            "default" => Some(Self::default()),
            "origin-when-crossorigin" => Some(Self::OriginWhenCrossOrigin),
            token => Self::parse(token),
        }
    }
    pub fn from_headers(headers: &HeaderMap) -> Option<Self> {
        headers
            .get_all("referrer-policy")
            .iter()
            .rev()
            .flat_map(|v| v.as_bytes().rsplit(|c| *c == b','))
            .find_map(|s| Self::parse(std::str::from_utf8(s.trim_ascii()).ok()?))
    }
}

pub(super) struct Referrer {
    source: Option<Url>,
    policy: Policy,
}

impl Referrer {
    pub fn new(document: &Url, frame: &Value, inherited: Policy, target: &Url) -> Option<Self> {
        let policy = match frame.get("referrerPolicy") {
            None => inherited,
            Some(v) => match v.as_str()? {
                "" => inherited,
                token => Policy::parse(token)?,
            },
        };
        let raw = match frame.get("referrer") {
            None => "about:client",
            Some(v) => v.as_str()?,
        };
        let source = match raw {
            "" => None,
            "about:client" => Some(document.clone()),
            _ => Some(Url::parse(raw).ok()?),
        };
        let mut state = Self { source, policy };
        if let Some(url) = &mut state.source {
            if !matches!(url.scheme(), "http" | "https") || url.origin() != document.origin() {
                return None;
            }
            url.set_username("").ok()?;
            url.set_password(None).ok()?;
            url.set_fragment(None);
        }
        state.apply(target);
        Some(state)
    }
    pub fn value(&self) -> Option<&str> {
        self.source.as_ref().map(Url::as_str)
    }
    pub fn redirect(&mut self, headers: &HeaderMap, target: &Url) {
        if let Some(policy) = Policy::from_headers(headers) {
            self.policy = policy;
        }
        self.apply(target);
    }
    fn apply(&mut self, target: &Url) {
        let Some(url) = &mut self.source else { return };
        let cross = url.origin() != target.origin();
        let downgrade = url.scheme() == "https" && target.scheme() == "http";
        use Policy::*;
        let omit = match self.policy {
            NoReferrer => true,
            SameOrigin => cross,
            StrictOrigin | StrictOriginWhenCrossOrigin | NoReferrerWhenDowngrade => downgrade,
            _ => false,
        };
        if omit {
            self.source = None;
        } else if url.as_str().len() > 4096
            || matches!(self.policy, Origin | StrictOrigin)
            || cross
                && matches!(
                    self.policy,
                    OriginWhenCrossOrigin | StrictOriginWhenCrossOrigin
                )
        {
            url.set_query(None);
            url.set_path("/");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn validate_worker_source_and_strip_credentials_and_fragment() {
        let doc = Url::parse("https://example.com/index").unwrap();
        for raw in [
            "https://example.org/",
            "http://example.com/",
            "data:,x",
            "about:blank",
            "/path",
        ] {
            assert!(
                Referrer::new(&doc, &json!({"referrer":raw}), Policy::default(), &doc).is_none()
            );
        }
        let init = json!({"referrer":"https://a:b@example.com:443/path?q=1#x"});
        let state = Referrer::new(&doc, &init, Policy::default(), &doc).unwrap();
        assert_eq!(state.value(), Some("https://example.com/path?q=1"));
    }
    #[test]
    fn last_recognized_policy_in_response() {
        let mut h = HeaderMap::new();
        h.append(
            "referrer-policy",
            "unsafe-url, no-referrer".parse().unwrap(),
        );
        h.append(
            "referrer-policy",
            "junk, OrIgIn , always, ".parse().unwrap(),
        );
        assert_eq!(Policy::from_headers(&h), Some(Policy::Origin));
        assert_eq!(Policy::meta("always"), Some(Policy::UnsafeUrl));
        assert_eq!(Policy::meta("no-referrer, origin"), None);
    }

    #[test]
    #[ignore = "run upstream/compare-referrer.sh"]
    fn chromium_referrer() {
        use Policy::*;
        let policies = [
            NoReferrerWhenDowngrade,
            StrictOriginWhenCrossOrigin,
            OriginWhenCrossOrigin,
            UnsafeUrl,
            Origin,
            SameOrigin,
            StrictOrigin,
            NoReferrer,
        ];
        let origins = [
            "http://a.test/",
            "http://b.test/",
            "https://a.test/",
            "https://b.test/",
        ];
        let rows = std::fs::read_to_string(std::env::var("CHROMIUM_REFERRER").unwrap()).unwrap();
        assert_eq!(rows.lines().count(), 640);
        for row in rows.lines() {
            let [p, a, b, len, shape]: [usize; 5] = row
                .split_whitespace()
                .map(|v| v.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let full = format!(
                "{}p?q={}",
                origins[a],
                "x".repeat(len - origins[a].len() - 4)
            );
            let doc = Url::parse(&full).unwrap();
            let dest = Url::parse(origins[b]).unwrap();
            let state = Referrer::new(&doc, &json!({}), policies[p], &dest).unwrap();
            assert_eq!(
                state.value(),
                [None, Some(origins[a]), Some(full.as_str())][shape],
                "{row}"
            );
        }
        eprintln!("Chromium matched 640 HTTP(S) referrer decisions");
    }
}
