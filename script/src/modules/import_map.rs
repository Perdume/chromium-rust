// Blink ImportMap, DocumentModulatorImpl and ParsedSpecifier. Each document
// owns one merged map. A failed parse must leave the live map unchanged.
use super::{failure, resolve};
use boa_engine::{JsNativeError, JsResult};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use url::Url;

type Specifiers = HashMap<String, Option<Url>>;

#[derive(Default)]
pub(super) struct Rules {
    imports: Specifiers,
    scopes: HashMap<String, Specifiers>,
    integrity: HashMap<Url, String>,
}

fn normalize(map: &serde_json::Map<String, Value>, base: &str) -> Specifiers {
    let mut result = HashMap::new();
    for (key, value) in map {
        if key.is_empty() {
            continue;
        }
        let normalized = resolve(key, base)
            .map(String::from)
            .unwrap_or_else(|_| key.clone());
        let address = value
            .as_str()
            .and_then(|s| resolve(s, base).ok())
            .filter(|url| !key.ends_with('/') || url.as_str().ends_with('/'));
        // Invalid addresses block resolution, including fallback to less
        // specific scopes. Later entries with the same normalized key win.
        result.insert(normalized, address);
    }
    result
}

impl Rules {
    pub fn parse(source: &str, base: &str) -> JsResult<Self> {
        let value: Value = serde_json::from_str(source).map_err(|_| {
            JsNativeError::syntax().with_message("Failed to parse import map: invalid JSON")
        })?;
        let object = value.as_object().ok_or_else(|| {
            JsNativeError::typ().with_message("Failed to parse import map: not an object")
        })?;
        let section = |name: &str| {
            let Some(value) = object.get(name) else {
                return Ok(None);
            };
            value.as_object().map(Some).ok_or_else(|| {
                JsNativeError::typ().with_message(format!(
                    "Failed to parse import map: \"{name}\" top-level key must be a JSON object."
                ))
            })
        };
        let mut rules = Self::default();
        if let Some(imports) = section("imports")? {
            rules.imports = normalize(imports, base);
        }
        if let Some(scopes) = section("scopes")? {
            let base_url = Url::parse(base).ok();
            for (key, map) in scopes {
                let entries = map.as_object().ok_or_else(|| {
                    JsNativeError::typ().with_message(format!("Failed to parse import map: the value of the scope with prefix \"{key}\" must be a JSON object."))
                })?;
                if let Ok(url) = Url::options().base_url(base_url.as_ref()).parse(key) {
                    rules.scopes.insert(url.into(), normalize(entries, base));
                }
            }
        }
        if let Some(integrity) = section("integrity")? {
            for (key, value) in integrity {
                if let (Ok(url), Some(metadata)) = (resolve(key, base), value.as_str()) {
                    rules.integrity.insert(url, metadata.into());
                }
            }
        }
        Ok(rules)
    }
}

fn matches(key: &str, value: &str) -> bool {
    key == value || (key.ends_with('/') && value.starts_with(key))
}

// The outer Option distinguishes an absent mapping from a blocking one.
fn lookup(rules: &Specifiers, key: &str, prefix: bool) -> Option<Option<Url>> {
    if let Some(exact) = rules.get(key) {
        return Some(exact.clone());
    }
    if !prefix {
        return None;
    }
    let (matched, address) = rules
        .iter()
        .filter(|(name, _)| matches(name, key))
        .max_by_key(|(name, _)| name.len())?;
    Some(address.as_ref().and_then(|base| {
        base.join(&key[matched.len()..])
            .ok()
            .filter(|url| url.as_str().starts_with(base.as_str()))
    }))
}

#[derive(Default)]
pub(super) struct ImportMaps {
    rules: Rules,
    // Keep complete (referrer, normalized specifier) pairs. Test prefixes
    // at merge time instead of storing their entire Cartesian product.
    resolved: HashMap<String, HashSet<String>>,
}

impl ImportMaps {
    pub fn integrity(&self, url: &Url) -> Option<&str> {
        self.rules.integrity.get(url).map(String::as_str)
    }

    pub fn merge(&mut self, new: Rules) {
        let merge = |existing: &mut Specifiers, more: Specifiers, scope: Option<&str>| {
            for (name, value) in more {
                if !self.resolved.iter().any(|(base, keys)| {
                    scope.is_none_or(|s| matches(s, base))
                        && keys.iter().any(|key| matches(&name, key))
                }) {
                    existing.entry(name).or_insert(value);
                }
            }
        };
        for (scope, entries) in new.scopes {
            merge(
                self.rules.scopes.entry(scope.clone()).or_default(),
                entries,
                Some(&scope),
            );
        }
        merge(&mut self.rules.imports, new.imports, None);
        for (key, value) in new.integrity {
            self.rules.integrity.entry(key).or_insert(value);
        }
    }

    pub fn resolve(&mut self, spec: &str, base: &str) -> JsResult<Url> {
        let parsed = resolve(spec, base).ok();
        if spec.is_empty()
            || (parsed.is_none()
                && (spec.starts_with('/') || spec.starts_with("./") || spec.starts_with("../")))
        {
            return Err(failure());
        }
        let key = parsed.as_ref().map_or(spec, Url::as_str);
        let prefix = parsed.as_ref().is_none_or(|url| {
            matches!(
                url.scheme(),
                "http" | "https" | "ftp" | "file" | "ws" | "wss"
            )
        });
        let mut scopes: Vec<_> = self
            .rules
            .scopes
            .iter()
            .filter(|(s, _)| matches(s, base))
            .collect();
        scopes.sort_unstable_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        let mapped = scopes
            .into_iter()
            .find_map(|(_, map)| lookup(map, key, prefix))
            .or_else(|| lookup(&self.rules.imports, key, prefix));
        if mapped.is_none() && parsed.is_none() {
            return Err(failure());
        }
        self.resolved
            .entry(base.into())
            .or_default()
            .insert(key.into());
        mapped.unwrap_or(parsed).ok_or_else(failure)
    }
}

#[cfg(test)]
mod tests;
