// Shared with the host. ByteString values map each octet to one scalar.
pub(super) fn unsafe_byte(b: u8) -> bool {
    (b < 32 && b != 9) || b == 127 || b"\"():<>?@[\\]{}".contains(&b)
}

pub(crate) fn no_cors(name: &str, value: &str) -> bool {
    // Web IDL ByteString is stored in a Rust String, one scalar per byte.
    if value.chars().take(129).count() > 128 {
        return false;
    }
    match name {
        "accept" => !value.bytes().any(unsafe_byte),
        "accept-language" | "content-language" => value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" *,-.;=".contains(&c)),
        "content-type" => {
            let mime = value.split(';').next().unwrap().trim_matches([' ', '\t']);
            !value.bytes().any(unsafe_byte)
                && [
                    "text/plain",
                    "multipart/form-data",
                    "application/x-www-form-urlencoded",
                ]
                .iter()
                .any(|allowed| mime.eq_ignore_ascii_case(allowed))
        }
        _ => false,
    }
}

pub(crate) fn simple_method(normalized: &str) -> bool {
    matches!(normalized, "GET" | "HEAD" | "POST")
}
