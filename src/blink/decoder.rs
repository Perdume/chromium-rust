// TextResourceDecoder (whole-buffer subset). See upstream/NOTICES.
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1252, X_USER_DEFINED};

type Charset = &'static Encoding;

fn byte_based(enc: Charset) -> Charset {
    if enc == UTF_16LE || enc == UTF_16BE {
        UTF_8
    } else {
        enc
    }
}

fn xml_decl(bytes: &[u8]) -> Option<Charset> {
    let declaration = bytes.strip_prefix(b"<?xml")?;
    let end = declaration.iter().position(|&b| b == b'>')?;
    let (_, tail) = std::str::from_utf8(&declaration[..end])
        .ok()?
        .split_once("encoding")?;
    let value = tail
        .trim_start_matches(|c| c <= ' ')
        .strip_prefix('=')?
        .trim_start_matches(|c| c <= ' ');
    let quote = value.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let (value, _) = value[1..].split_once(quote)?;
    Encoding::for_label(value.as_bytes()).map(byte_based)
}

fn detect(bytes: &[u8], mime: &str, label: Option<&str>) -> Charset {
    if let Some(enc) = label.and_then(|v| Encoding::for_label(v.as_bytes())) {
        return enc;
    }
    let html = mime == "text/html";
    let xml = matches!(mime, "text/xml" | "application/xml") || mime.ends_with("+xml");
    if html || xml {
        if bytes.starts_with(b"<\0?\0x\0") {
            return UTF_16LE;
        }
        if bytes.starts_with(b"\0<\0?\0x") {
            return UTF_16BE;
        }
        if html && let Some(enc) = super::meta::sniff(bytes) {
            return if enc == X_USER_DEFINED {
                WINDOWS_1252
            } else {
                byte_based(enc)
            };
        }
        if let Some(enc) = xml_decl(bytes) {
            return enc;
        }
    }
    // Until a locale-aware detector is available, preserve valid UTF-8.
    if xml || mime == "application/json" || std::str::from_utf8(bytes).is_ok() {
        UTF_8
    } else {
        WINDOWS_1252
    }
}

pub fn decode(bytes: &[u8], mime: &str, label: Option<&str>) -> String {
    let (enc, skip) = Encoding::for_bom(bytes).unwrap_or_else(|| (detect(bytes, mime, label), 0));
    enc.decode_without_bom_handling(&bytes[skip..])
        .0
        .into_owned()
}
pub fn file(path: std::path::PathBuf) -> std::io::Result<String> {
    Ok(decode(&std::fs::read(path)?, "text/html", None))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bom_before_http_before_meta() {
        assert_eq!(
            decode(b"\xef\xbb\xbffoo", "text/html", Some("utf-16be")),
            "foo"
        );
        assert_eq!(decode(b"\xff\xfef\0o\0o\0", "text/html", None), "foo");
        assert_eq!(decode(b"\xfe\xff\0f\0o\0o", "text/html", None), "foo");
        assert!(
            decode(b"<meta charset=utf-8>\x80", "text/html", Some("iso-8859-1")).ends_with('€')
        );
    }
    #[test]
    fn legacy_charsets() {
        assert!(
            decode(b"<meta charset=euc-kr>\xc7\xd1\xb1\xdb", "text/html", None).ends_with("한글")
        );
        assert!(decode(b"<meta charset=x-user-defined>\x80", "text/html", None).ends_with('€'));
        assert!(
            decode("<meta charset=utf-16>한글".as_bytes(), "text/html", None).ends_with("한글")
        );
        assert!(
            decode(
                b"<?xml encoding='windows-1252'?><x>\x80",
                "application/xml",
                None
            )
            .ends_with('€')
        );
        assert_eq!(decode(b"\xef\xbb", "text/html", None), "ï»");
    }
}
