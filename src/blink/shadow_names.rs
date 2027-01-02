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
pub(super) fn custom_name(name: &str) -> bool {
    name.starts_with(|c:char| c.is_ascii_lowercase()) && name.contains('-')
    && !matches!(name,"annotation-xml"|"color-profile"|"font-face"|"font-face-src"|"font-face-uri"|"font-face-format"|"font-face-name"|"missing-glyph")
    && name.chars().all(|c|matches!(c,'-'|'.'|'0'..='9'|'_'|'a'..='z'|'\u{B7}'|'\u{C0}'..='\u{D6}'|'\u{D8}'..='\u{F6}'|'\u{F8}'..='\u{37D}'|'\u{37F}'..='\u{1FFF}'|'\u{200C}'..='\u{200D}'|'\u{203F}'..='\u{2040}'|'\u{2070}'..='\u{218F}'|'\u{2C00}'..='\u{2FEF}'|'\u{3001}'..='\u{D7FF}'|'\u{F900}'..='\u{FDCF}'|'\u{FDF0}'..='\u{FFFD}'|'\u{10000}'..='\u{EFFFF}'))
}
