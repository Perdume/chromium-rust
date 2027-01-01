// ModuleScriptLoader::FetchInternal and ModuleTreeLinker::FetchDescendants.
// The initiator remains the document. Only a previously accepted module
// can supply a different referrer and inherited response policy.
use super::{Policy, cors::Cors, fetch, referrer::Referrer};
use serde_json::Value;
use url::Url;

pub struct ModuleSource {
    url: Url,
    policy: Policy,
    include: bool,
}

pub struct ModuleRequest {
    cors: Cors,
    referrer: Referrer,
    policy: Policy,
    include: bool,
}

impl ModuleRequest {
    pub fn new(
        document: &Url,
        raw: &str,
        frame: &Value,
        default: Policy,
        modules: &[ModuleSource],
    ) -> Option<(Url, Self)> {
        let absolute = Url::parse(raw).ok()?;
        let url = fetch::target(document, absolute.as_str(), true)?;
        let (source, policy, include) = if frame["parent"].is_null() {
            let policy = frame["policy"]
                .as_str()
                .and_then(Policy::parse)
                .unwrap_or(default);
            (document, policy, frame["include"].as_bool()?)
        } else {
            let index = usize::try_from(frame["parent"].as_u64()?).ok()?;
            let parent = modules.get(index)?;
            (&parent.url, parent.policy, parent.include)
        };
        let cors = Cors::new(document, if include { "include" } else { "same-origin" })?;
        let referrer = Referrer::new(source, &Value::Null, policy, &url)?;
        Some((
            url,
            Self {
                cors,
                referrer,
                policy,
                include,
            },
        ))
    }

    pub(super) fn load(
        &self,
        web: &ureq::Agent,
        url: &Url,
    ) -> Option<ureq::http::Response<ureq::Body>> {
        // Do not expose the navigation cookie jar to other origins.
        let cross = url.origin().ascii_serialization() != self.cors.origin;
        let agent = if cross {
            ureq::Agent::new_with_config(web.config().clone())
        } else {
            web.clone()
        };
        let mut request = agent.get(url.as_str()).header("origin", &self.cors.origin);
        if let Some(value) = self.referrer.value() {
            request = request.header("referer", value);
        }
        let response = request.config().max_redirects(0).build().call().ok()?;
        if cross {
            self.cors.check(response.headers())?;
        }
        Some(response)
    }

    pub(super) fn source(&self, url: &Url, headers: &ureq::http::HeaderMap) -> ModuleSource {
        ModuleSource {
            url: url.clone(),
            policy: Policy::from_headers(headers).unwrap_or(self.policy),
            include: self.include,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn validate_module_initiator_and_parent_before_sending() {
        let doc = Url::parse("https://a.test/page").unwrap();
        let root = json!({"include":true,"policy":"unsafe-url"});
        let policy = Policy::default();
        for invalid in [
            "file:///tmp/a",
            "data:,x",
            "http://a.test/",
            "https://other.test/",
            "https://user@a.test/",
            "https://a.test:22/path",
            "/relative",
        ] {
            assert!(
                ModuleRequest::new(&doc, invalid, &root, policy, &[]).is_none(),
                "{invalid}"
            );
        }
        let raw = "https://a.test:4433/m.js#x";
        let (url, req) = ModuleRequest::new(&doc, raw, &root, policy, &[]).unwrap();
        assert_eq!(url.as_str(), "https://a.test:4433/m.js");
        assert_eq!(req.referrer.value(), Some(doc.as_str()));
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("referrer-policy", "no-referrer".parse().unwrap());
        let sources = [req.source(&url, &headers)];
        let child = json!({"parent":0,"include":false,"policy":"unsafe-url","origin":"https://forged.test"});
        assert!(ModuleRequest::new(&doc, raw, &child, policy, &[]).is_none());
        let (_, next) = ModuleRequest::new(&doc, raw, &child, policy, &sources).unwrap();
        assert_eq!(next.referrer.value(), None);
        assert_eq!(next.cors.origin, "https://a.test");
        headers.insert("access-control-allow-origin", "*".parse().unwrap());
        assert!(next.cors.check(&headers).is_none());
    }
}
