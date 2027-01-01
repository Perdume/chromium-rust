// net/http/http_util.cc, services/network/public/cpp/cors/cors.cc and
// Blink FetchUtils. Names have already passed HTTP token validation.
pub(super) fn forbidden_method(method: &str) -> bool {
    ["CONNECT", "TRACE", "TRACK"]
        .iter()
        .any(|m| method.eq_ignore_ascii_case(m))
}

pub(super) fn request_header(name: &str, value: &str) -> bool {
    if name.starts_with("proxy-") || name.starts_with("sec-") {
        return false;
    }
    match name {
        "accept-charset"
        | "accept-encoding"
        | "access-control-request-headers"
        | "access-control-request-method"
        | "connection"
        | "content-length"
        | "cookie"
        | "cookie2"
        | "date"
        | "dnt"
        | "expect"
        | "host"
        | "keep-alive"
        | "origin"
        | "referer"
        | "set-cookie"
        | "te"
        | "trailer"
        | "transfer-encoding"
        | "upgrade"
        | "user-agent"
        | "via" => false,
        "x-http-method" | "x-http-method-override" | "x-method-override" => {
            // HttpUtil::ValuesIterator splits at unquoted commas only.
            let mut quoted = false;
            let mut escaped = false;
            !value
                .split(|c| {
                    if escaped {
                        escaped = false
                    } else if quoted && c == '\\' {
                        escaped = true
                    } else if c == '"' {
                        quoted = !quoted
                    }
                    c == ',' && !quoted
                })
                .any(|part| forbidden_method(part.trim_matches([' ', '\t'])))
        }
        _ => true,
    }
}

#[path = "safelist.rs"]
mod safelist;
pub(super) use safelist::{no_cors, simple_method};
pub(super) fn normalize_method(method: String) -> String {
    let upper = method.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "GET" | "POST" | "DELETE" | "HEAD" | "OPTIONS" | "PUT"
    ) {
        upper
    } else {
        method
    }
}
#[test]
#[ignore = "run via upstream/compare-request.sh"]
fn blink_request_checks() {
    let data = std::fs::read_to_string(std::env::var("BLINK_REQUEST_VECTORS").unwrap()).unwrap();
    let mut lines = data.lines();
    for b in 0..=255 {
        assert_eq!(
            safelist::unsafe_byte(b),
            lines.next().unwrap() == "1",
            "byte {b}"
        );
    }
    let mut count = 0;
    for line in lines {
        let mut fields = line.split_ascii_whitespace();
        let method = fields.next().unwrap();
        let normalized = normalize_method(method.to_owned());
        assert_eq!(normalized, fields.next().unwrap(), "{method}");
        assert_eq!(
            forbidden_method(method),
            fields.next().unwrap() == "1",
            "{method}"
        );
        assert_eq!(
            simple_method(&normalized),
            fields.next().unwrap() == "1",
            "{method}"
        );
        count += 1;
    }
    assert_eq!(count, 1360);
    println!("Blink and network matched {count} method cases and 256 CORS byte classifications");
}
