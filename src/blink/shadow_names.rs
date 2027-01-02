// Blink Element::IsValidShadowHostName and valid custom element names.
pub(super) fn valid_host(name: &str) -> bool {
    matches!(
        name,
        "article"
            | "aside"
            | "blockquote"
            | "body"
            | "div"
            | "footer"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "nav"
            | "main"
            | "p"
            | "section"
            | "span"
    )
}
pub(crate) fn custom_name(name: &str) -> bool {
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.contains('-') {
        return false;
    }
    if matches!(
        name,
        "annotation-xml"
            | "color-profile"
            | "font-face"
            | "font-face-src"
            | "font-face-uri"
            | "font-face-format"
            | "font-face-name"
            | "missing-glyph"
    ) {
        return false;
    }
    // Document::ParseElementLocalName takes the ASCII alpha initial branch.
    !name.bytes().any(|b| {
        b.is_ascii_uppercase() || matches!(b, 0 | b' ' | b'\t' | b'\n' | b'\r' | 12 | b'/' | b'>')
    })
}
