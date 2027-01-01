//! Rust ports from Chromium 156.0.8078.159. See upstream/ for revisions and notices.
pub mod decoder;
pub mod images;
pub mod integrity;
pub mod loader;
mod meta;
mod natural_sizing;
mod srcset;
pub mod supports;
pub mod tree;

// Document::UpdateTitle and CanonicalizedTitle in core/dom/document.cc.
// Blink preserves vertical tab and non-ASCII spaces, unlike split_whitespace.
pub fn title(input: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in input.chars() {
        if (c <= ' ' && c != '\u{b}') || c == '\u{7f}' {
            space = !out.is_empty();
        } else {
            if space {
                out.push(' ');
                space = false
            }
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn title_control_characters() {
        assert_eq!(
            super::title(" \n a\t  b\u{7f}c\u{b}\u{a0} "),
            "a b c\u{b}\u{a0}"
        );
        assert_eq!(super::title("  \r\n"), "");
    }
}
