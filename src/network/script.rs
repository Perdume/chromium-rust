// ModuleScriptLoader::FetchInternal and ModuleTreeLinker::FetchDescendants.
// The initiator remains the document. Only a previously accepted script
// can supply a different referrer and inherited response policy.
use super::{
    Policy,
    cors::{Chain, NoCors},
    fetch,
    redirect::{MAX_REDIRECTS, location},
    referrer::Referrer,
};
use serde_json::Value;
use url::Url;

pub struct ScriptSource {
    pub(crate) url: Url,
    pub(crate) policy: Policy,
    pub(crate) include: bool,
    pub(crate) muted: bool,
}

enum Access {
    Cors(Chain),
    NoCors(NoCors),
}
pub struct ScriptRequest {
    access: Access,
    referrer: Referrer,
    policy: Policy,
    include: bool,
}

impl ScriptRequest {
    // ScriptFetchOptions::CreateFetchParameters. Missing crossorigin
    // uses no-cors. An empty or invalid attribute means anonymous.
    pub fn classic(
        document: &Url,
        url: &Url,
        cors: Option<bool>,
        token: Option<&str>,
        default: Policy,
        integrity: &str,
    ) -> Option<Self> {
        let policy = token.and_then(Policy::parse).unwrap_or(default);
        let access = match cors {
            None => Access::NoCors(NoCors::new(
                document,
                url,
                "GET",
                "follow",
                integrity,
                &Default::default(),
            )?),
            Some(include) => Access::Cors(Chain::new(
                document,
                url,
                if include { "include" } else { "same-origin" },
            )?),
        };
        Some(Self {
            access,
            referrer: Referrer::new(document, &Value::Null, policy, url)?,
            policy,
            include: cors.unwrap_or(false),
        })
    }

    pub fn module(
        document: &Url,
        raw: &str,
        frame: &Value,
        default: Policy,
        modules: &[ScriptSource],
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
                access: Access::Cors(cors),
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
        integrity: &str,
    ) -> Option<ureq::http::Response<ureq::Body>> {
        // Preserve the fragment for import.meta and the script's base URL.
        // It never goes on the wire. All hops share the original timeout.
        let start = std::time::Instant::now();
        for hop in 0..=MAX_REDIRECTS {
            let cross = match &self.access {
                Access::Cors(chain) => chain.active,
                Access::NoCors(state) => state.opaque(url),
            };
            let agent = if cross {
                ureq::Agent::new_with_config(web.config().clone())
            } else {
                web.clone()
            };
            let mut request = agent.get(&url[..url::Position::AfterQuery]);
            if let Access::Cors(chain) = &self.access {
                request = request.header("origin", &chain.policy.origin);
            }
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
            match &self.access {
                Access::Cors(chain) => chain.check(response.headers())?,
                Access::NoCors(state) => state.check(url, response.headers())?,
            }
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
            match &mut self.access {
                Access::Cors(chain) => chain.follow(url, &next),
                Access::NoCors(state) => state.redirect(url, &next, integrity)?,
            }
            self.referrer.redirect(response.headers(), &next);
            *url = next;
        }
        None
    }

    pub(super) fn source(
        &self,
        url: &Url,
        module_headers: Option<&ureq::http::HeaderMap>,
    ) -> ScriptSource {
        let muted = matches!(&self.access, Access::NoCors(state) if state.opaque(url));
        // Only modules adopt the response policy. A sanitized classic
        // script has about:blank as its base and sends no referrer.

        ScriptSource {
            url: url.clone(),
            muted,
            policy: if muted {
                Policy::NoReferrer
            } else {
                module_headers
                    .and_then(Policy::from_headers)
                    .unwrap_or(self.policy)
            },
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
                ScriptRequest::module(&doc, invalid, &root, policy, &[]).is_none(),
                "{invalid}"
            );
        }
        let raw = "https://a.test:4433/m.js#x";
        let (url, req) = ScriptRequest::module(&doc, raw, &root, policy, &[]).unwrap();
        assert_eq!(url.as_str(), raw);
        assert_eq!(req.referrer.value(), Some(doc.as_str()));
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert("referrer-policy", "no-referrer".parse().unwrap());
        let sources = [req.source(&url, Some(&headers))];
        let child = json!({"parent":0,"include":false,"policy":"unsafe-url","origin":"https://forged.test"});
        assert!(ScriptRequest::module(&doc, raw, &child, policy, &[]).is_none());
        let (_, next) = ScriptRequest::module(&doc, raw, &child, policy, &sources).unwrap();
        assert_eq!(next.referrer.value(), None);
        let Access::Cors(chain) = next.access else {
            panic!()
        };
        assert_eq!(chain.policy.origin, "https://a.test");
        headers.insert("access-control-allow-origin", "*".parse().unwrap());
        assert!(chain.check(&headers).is_none());
    }
}
