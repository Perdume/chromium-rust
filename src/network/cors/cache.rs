// services/network/cors/preflight_{cache,result,controller}.cc.
// Store only OPTIONS permissions, never response bodies or author values.
use super::{Cors, safelist, single, tokens};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use ureq::http::HeaderMap;
use url::Url;

const MAX_ENTRIES: usize = 1024;
const MAX_KEY_LENGTH: usize = 1024;
const PURGE_UNIT: usize = 10;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::network) enum Mode {
    Normal,
    Refresh,
    Disabled,
}
impl Mode {
    // WebURLRequest::GetLoadFlagsForWebUrlRequest, RetrieveCacheFlags.
    pub(in crate::network) fn parse(value: &str) -> Option<Self> {
        match value {
            "default" | "force-cache" => Some(Self::Normal),
            "reload" | "no-cache" => Some(Self::Refresh),
            "no-store" => Some(Self::Disabled),
            _ => None,
        }
    }
}

fn max_age(value: Option<&str>) -> Duration {
    let seconds = value.and_then(|s| s.parse::<i64>().ok()).unwrap_or(5);
    Duration::from_secs(seconds.clamp(0, 7200) as u64)
}

pub(super) struct Permission {
    include: bool,
    methods: HashSet<String>,
    headers: HashSet<String>,
    expires: Instant,
}

impl Permission {
    pub fn parse(cors: &Cors, h: &HeaderMap, now: Instant) -> Option<Self> {
        Some(Self {
            include: cors.include,
            methods: tokens(h, "access-control-allow-methods", false)?,
            headers: tokens(h, "access-control-allow-headers", true)?,
            expires: now + max_age(single(h, "access-control-max-age")),
        })
    }
    // Used for both freshly received preflights and cached permissions.
    // A zero lifetime still authorizes the current request.
    pub fn allows(&self, cors: &Cors, method: &str, names: &[&str]) -> bool {
        if !self.include && cors.include {
            return false;
        }
        if !(safelist::simple_method(method)
            || self.methods.contains(method)
            || !self.include && self.methods.contains("*"))
        {
            return false;
        }
        let wildcard = !self.include && self.headers.contains("*");
        names
            .iter()
            .all(|&s| self.headers.contains(s) || wildcard && s != "authorization")
    }
}

// Each network client owns its cache. Only top-level windows can issue
// Fetch, so the initiator also identifies the top-level partition here.
#[derive(Debug, PartialEq, Eq, Hash)]
pub(super) struct Key(String, String);
impl Key {
    pub fn new(cors: &Cors, url: &Url) -> Option<Self> {
        (url.as_str().len() < MAX_KEY_LENGTH)
            .then(|| Self(cors.origin.clone(), url.as_str().to_owned()))
    }
}

#[derive(Default)]
pub(in crate::network) struct Cache(HashMap<Key, Permission>);
impl Cache {
    pub(super) fn permits(
        &mut self,
        key: &Key,
        cors: &Cors,
        method: &str,
        names: &[&str],
        now: Instant,
    ) -> bool {
        let Some(result) = self.0.get(key) else {
            return false;
        };
        if now < result.expires && result.allows(cors, method, names) {
            return true;
        }
        self.0.remove(key);
        false
    }

    pub(super) fn insert(&mut self, key: Key, result: Permission) {
        if self.0.len() >= MAX_ENTRIES && !self.0.contains_key(&key) {
            // Use the randomized map order for the ten evictions.
            self.0
                .extract_if(|_, _| true)
                .take(PURGE_UNIT)
                .for_each(drop);
        }
        self.0.insert(key, result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(host: &str) -> Cors {
        Cors {
            origin: format!("https://{host}"),
            include: false,
        }
    }

    fn permission(cors: &Cors, now: Instant) -> Permission {
        let mut h = HeaderMap::new();
        h.insert(
            "access-control-allow-methods",
            "PATCH, PUT".parse().unwrap(),
        );
        h.insert("access-control-allow-headers", "X-A".parse().unwrap());
        Permission::parse(cors, &h, now).unwrap()
    }

    #[test]
    fn partition_expiration_and_insufficient_grants() {
        let mut cache = Cache::default();
        let now = Instant::now();
        let a = origin("a.test");
        let b = origin("b.test");
        let url = Url::parse("https://a.test:444/item").unwrap();
        let key = || Key::new(&a, &url).unwrap();
        cache.insert(key(), permission(&a, now));
        assert!(!cache.permits(&Key::new(&b, &url).unwrap(), &b, "PATCH", &["x-a"], now));
        assert!(cache.permits(
            &key(),
            &a,
            "PATCH",
            &["x-a"],
            now + Duration::from_millis(4999)
        ));
        assert!(!cache.permits(&key(), &a, "PATCH", &["x-a"], now + Duration::from_secs(5)));
        assert!(cache.0.is_empty());
        for (method, header) in [("PUT", "x-b"), ("patch", "x-a"), ("PUT", "authorization")] {
            cache.insert(key(), permission(&a, now));
            assert!(!cache.permits(&key(), &a, method, &[header], now));
            assert!(cache.0.is_empty());
        }
    }

    #[test]
    fn cache_bounds_and_replacement() {
        let mut cache = Cache::default();
        let now = Instant::now();
        let a = origin("a.test");
        let base = "https://a.test:444/";
        for size in [1023, 1024] {
            let url = Url::parse(&format!("{base}{}", "x".repeat(size - base.len()))).unwrap();
            assert_eq!(Key::new(&a, &url).is_some(), size == 1023);
        }
        let key = |n: usize| Key::new(&a, &Url::parse(&format!("{base}{n}")).unwrap()).unwrap();
        for i in 0..1024 {
            cache.insert(key(i), permission(&a, now));
        }
        cache.insert(key(0), permission(&a, now));
        assert_eq!(cache.0.len(), 1024);
        cache.insert(key(1024), permission(&a, now));
        assert_eq!(cache.0.len(), 1015);
        assert!(cache.0.contains_key(&key(1024)));
    }

    #[test]
    #[ignore = "run upstream/compare-preflight.sh"]
    fn chromium_max_age() {
        let cases = std::fs::read_to_string(std::env::var("CHROMIUM_PREFLIGHT").unwrap()).unwrap();
        assert_eq!(cases.lines().count(), 100017);
        for line in cases.lines() {
            let (raw, seconds) = line.split_once('\t').unwrap();
            let value = (raw != "<absent>").then_some(raw);
            assert_eq!(
                max_age(value).as_secs(),
                seconds.parse::<u64>().unwrap(),
                "{raw:?}"
            );
        }
        eprintln!("Chromium matched 100017 preflight lifetime decisions");
    }
}
