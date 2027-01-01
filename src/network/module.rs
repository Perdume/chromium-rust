// ModuleScriptLoader::FetchInternal and ModuleTreeLinker::FetchDescendants.
// The initiator remains the document. Only a previously accepted module
// can supply a different referrer and inherited response policy.
use super::{
    Policy,
    cors::Chain,
    fetch,
    redirect::{MAX_REDIRECTS, location},
    referrer::Referrer,
};
use serde_json::Value;
use url::Url;

pub struct ModuleSource {
    pub(crate) url: Url,
    policy: Policy,
    include: bool,
}

pub struct ModuleRequest {
    cors: Chain,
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
        let url = fetch::resolve(document, absolute.as_str(), true)?;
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
        let cors = Chain::new(
            document,
            &url,
            if include { "include" } else { "same-origin" },
        )?;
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
        &mut self,
        web: &ureq::Agent,
        url: &mut Url,
    ) -> Option<ureq::http::Response<ureq::Body>> {
        // Preserve the fragment for import.meta and the script's base URL.
        // It never goes on the wire. All hops share the original timeout.
        let start = std::time::Instant::now();
        for hop in 0..=MAX_REDIRECTS {
            let agent = if self.cors.active {
                ureq::Agent::new_with_config(web.config().clone())
            } else {
                web.clone()
            };
            let mut request = agent
                .get(&url[..url::Position::AfterQuery])
                .header("origin", &self.cors.policy.origin);
            if let Some(value) = self.referrer.value() {
                request = request.header("referer", value);
            }
            let remaining = match web.config().timeouts().global {
                Some(timeout) => Some(timeout.checked_sub(start.elapsed())?),
                None => None,
            };
            let response = request
                .config()
                .timeout_global(remaining)
                .max_redirects(0)
                .build()
                .call()
                .ok()?;
            self.cors.check(response.headers())?;
            let Some(raw) = location(response.status().as_u16(), response.headers()).ok()? else {
                return Some(response);
            };
            if hop == MAX_REDIRECTS || raw.len() > 8192 {
                return None;
            }
            let mut next = fetch::resolve(url, &raw, true)?;
            // RedirectInfo::ComputeRedirectInfo copies the previous fragment
            // only when Location has no fragment, even an explicitly empty one.
            if next.fragment().is_none() {
                next.set_fragment(url.fragment());
            }
            if next.as_str().len() > 8192 {
                return None;
            }
            self.cors.follow(url, &next);
            self.referrer.redirect(response.headers(), &next);
            *url = next;
        }
        None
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
        assert_eq!(url.as_str(), raw);
        assert_eq!(req.referrer.value(), Some(doc.as_str()));
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("referrer-policy", "no-referrer".parse().unwrap());
        let sources = [req.source(&url, &headers)];
        let child = json!({"parent":0,"include":false,"policy":"unsafe-url","origin":"https://forged.test"});
        assert!(ModuleRequest::new(&doc, raw, &child, policy, &[]).is_none());
        let (_, next) = ModuleRequest::new(&doc, raw, &child, policy, &sources).unwrap();
        assert_eq!(next.referrer.value(), None);
        assert_eq!(next.cors.policy.origin, "https://a.test");
        headers.insert("access-control-allow-origin", "*".parse().unwrap());
        assert!(next.cors.check(&headers).is_none());
    }
}
