// Rust port of HTMLMetaCharsetParser and EncodingFromMetaAttributes.
// See upstream/NOTICES for original copyright notices and redistribution terms.
use encoding_rs::{Encoding, WINDOWS_1252};
use html5ever::tokenizer::{
    BufferQueue, StartTag, Tag, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind,
};
use std::cell::Cell;

type Charset = &'static Encoding;
const ALWAYS_SCAN: usize = 1024;

// HTML's algorithm for the content attribute differs from HTTP parameter parsing.
fn extract_charset(mut value: &str) -> Option<&str> {
    while let Some(i) = value
        .as_bytes()
        .windows(7)
        .position(|v| v.eq_ignore_ascii_case(b"charset"))
    {
        value = value[i + 7..].trim_start_matches(|c| c <= ' ');
        let Some(tail) = value.strip_prefix('=') else {
            continue;
        };
        let tail = tail.trim_start_matches(|c| c <= ' ');
        if let Some(quote @ ('\'' | '"')) = tail.chars().next() {
            return tail[1..].split_once(quote).map(|(v, _)| v);
        }
        return tail
            .split(|c| c <= ' ' || matches!(c, '\'' | '"' | ';'))
            .next();
    }
    None
}

fn from_attributes(tag: &Tag) -> Option<Charset> {
    let mut pragma = false;
    let mut content = None;
    for attr in &tag.attrs {
        let value = &*attr.value;
        match &*attr.name.local {
            "charset" => return Encoding::for_label(value.as_bytes()),
            "http-equiv" => pragma = value.eq_ignore_ascii_case("content-type"),
            "content" => content = extract_charset(value),
            _ => {}
        }
    }
    if !pragma {
        return None;
    }
    Encoding::for_label(content?.as_bytes())
}

#[derive(Default)]
struct Scanner {
    left_head: Cell<bool>,
    beyond_prefix: Cell<bool>,
    found: Cell<Option<Charset>>,
}
impl TokenSink for Scanner {
    type Handle = ();
    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        use TokenSinkResult::*;
        if let Token::TagToken(tag) = token {
            let start = tag.kind == StartTag;
            let name = &*tag.name;
            if start
                && name == "meta"
                && let Some(enc) = from_attributes(&tag)
            {
                self.found.set(Some(enc));
                return Script(());
            }
            match name {
                "html" | "head" if start => {}
                "script" | "noscript" | "style" | "link" | "meta" | "object" | "title" | "base" => {
                }
                _ => self.left_head.set(true),
            }
            if self.beyond_prefix.get() && self.left_head.get() {
                return Script(());
            }
            if start {
                return match name {
                    "title" | "textarea" => RawData(RawKind::Rcdata),
                    "script" => RawData(RawKind::ScriptData),
                    "style" | "noscript" | "xmp" | "iframe" | "noembed" | "noframes" => {
                        RawData(RawKind::Rawtext)
                    }
                    "plaintext" => Plaintext,
                    _ => Continue,
                };
            }
        }
        Continue
    }
}

// Feed complete tokens across the 1024-byte boundary. Raw text in script,
// comments, attributes and title must never be mistaken for a declaration.
pub fn sniff(bytes: &[u8]) -> Option<Charset> {
    let tokenizer = Tokenizer::new(Scanner::default(), Default::default());
    let queue = BufferQueue::default();
    let (prefix, rest) = bytes.split_at(bytes.len().min(ALWAYS_SCAN));
    for part in std::iter::once(prefix).chain(rest.chunks(4096)) {
        let (text, _) = WINDOWS_1252.decode_without_bom_handling(part);
        queue.push_back(text.as_ref().into());
        let _ = tokenizer.feed(&queue);
        if let Some(found) = tokenizer.sink.found.get() {
            return Some(found);
        }
        if tokenizer.sink.left_head.get() {
            break;
        }
        tokenizer.sink.beyond_prefix.set(true);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use encoding_rs::{EUC_KR, UTF_8};
    #[test]
    fn pragma_attribute_order_and_quotes() {
        assert_eq!(
            extract_charset("charset bad CHARSET = 'utf-8';other"),
            Some("utf-8")
        );
        assert_eq!(extract_charset("charset='utf-8"), None);
        assert_eq!(
            sniff(br#"<meta CONTENT="text/html; charset='euc-kr'" http-equiv=Content-Type>"#),
            Some(EUC_KR)
        );
        assert_eq!(
            sniff(br#"<meta http-equiv=content-type content="charset=latin1" charset=UTF-8>"#),
            Some(UTF_8)
        );
        assert_eq!(sniff(b"<meta content='charset=utf-8'>"), None);
    }
    #[test]
    fn ignores_pseudo_tags() {
        let html = br#"<!--<meta charset=utf-8>--><title><meta charset=utf-8></title>
        <script>let a='<meta charset=utf-8>';</script><noscript><meta charset=utf-8></noscript>
        <style><meta charset=utf-8></style><meta charset=invalid><meta charset=euc-kr>"#;
        assert_eq!(sniff(html), Some(EUC_KR));
    }
    #[test]
    fn head_and_1024_byte_rule() {
        for (start, n, want) in [
            ("<head>", 1400, Some(UTF_8)),
            ("<body>", 1100, None),
            ("<body>", 60, Some(UTF_8)),
            ("<head>", 1015, Some(UTF_8)),
        ] {
            let html = format!("{start}{}<meta charset=utf-8>", " ".repeat(n));
            assert_eq!(sniff(html.as_bytes()), want);
        }
    }
}
