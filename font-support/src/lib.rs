// Blink css_parsing_utils::IsSupportedKeyword{Format,Tech} and
// AtRuleDescriptorParser's IsSupportedFontFormat, limited to the Rust
// backend. See upstream/NOTICES. Inputs are CSS-decoded names.
#![forbid(unsafe_code)]

pub fn format(name: &str) -> bool {
    ["collection", "opentype", "truetype", "woff", "woff2"]
        .iter()
        .any(|keyword| name.eq_ignore_ascii_case(keyword))
}

pub fn technology(name: &str) -> bool {
    name.eq_ignore_ascii_case("features-opentype") || name.eq_ignore_ascii_case("variations")
}

// Only format() in src accepts legacy, quoted variation hints.
pub fn source_format(name: &str, quoted: bool) -> bool {
    format(name)
        || quoted
            && name
                .to_ascii_lowercase()
                .strip_suffix("-variations")
                .is_some_and(|base| base != "collection" && format(base))
}
