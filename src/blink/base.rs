// Document::ProcessBaseElement. The caller chooses the first base[href]
// in tree order, even when its value ends up being ignored.
use url::Url;

pub fn resolve(document: &Url, href: &str) -> Option<Url> {
    let value = href.trim_matches([' ', '\n', '\r', '\t', '\x0c']);
    if value.is_empty() {
        return None;
    }
    document
        .join(value)
        .ok()
        .filter(|url| !matches!(url.scheme(), "javascript" | "data"))
}
