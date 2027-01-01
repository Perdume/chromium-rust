// net/http/http_response_headers.cc and HttpStreamParser::ParseResponseHeaders.
// An ambiguous Location is an error, not permission to pick a destination.
use ureq::http::HeaderMap;

pub(super) const MAX_REDIRECTS: usize = 20;

fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

pub(super) fn location(status: u16, headers: &HeaderMap) -> Result<Option<String>, ()> {
    let mut fields = headers
        .get_all("location")
        .iter()
        .map(|v| v.as_bytes().trim_ascii());
    let Some(value) = fields.next() else {
        return Ok(None);
    };
    if fields.any(|other| value != other) {
        return Err(());
    }
    if value.is_empty() || !is_redirect(status) {
        return Ok(None);
    }
    // EscapeNonASCII operates on the original bytes before URL parsing.
    let mut result = String::with_capacity(value.len());
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &b in value {
        if b.is_ascii() {
            result.push(char::from(b));
        } else {
            result.push('%');
            result.push(char::from(HEX[(b >> 4) as usize]));
            result.push(char::from(HEX[(b & 15) as usize]));
        }
    }
    Ok(Some(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ureq::http::HeaderValue;
    #[test]
    fn location_validation() {
        let mut headers = HeaderMap::new();
        headers.append("location", "/one".parse().unwrap());
        assert_eq!(location(300, &headers), Ok(None));
        assert_eq!(location(308, &headers), Ok(Some("/one".into())));
        headers.append("location", "/another".parse().unwrap());
        assert_eq!(location(301, &headers), Err(()));
    }
    #[test]
    #[ignore = "run upstream/compare-location.sh"]
    fn chromium_location() {
        let cases: [&[&str]; 7] = [
            &[],
            &[""],
            &["/x"],
            &["/x", "/x"],
            &["/x", "/y"],
            &["", "/y"],
            &["../a,b%2F#x"],
        ];
        let vectors = std::fs::read_to_string(std::env::var("CHROMIUM_LOCATION").unwrap()).unwrap();
        assert_eq!(vectors.lines().count(), 3628);
        for line in vectors.lines() {
            let mut fields = line.split(' ');
            let code = fields.next().unwrap().parse().unwrap();
            let i: usize = fields.next().unwrap().parse().unwrap();
            let expected = fields.next().unwrap();
            let mut h = HeaderMap::new();
            if i >= 128 {
                h.append(
                    "location",
                    HeaderValue::from_bytes(&[b'/', i as u8]).unwrap(),
                );
            } else {
                for v in cases[i] {
                    h.append("location", v.parse().unwrap());
                }
            }
            let value = location(code, &h);
            let actual = match &value {
                Err(()) => "error",
                Ok(None) => "none",
                Ok(Some(url)) => url,
            };
            assert_eq!(actual, expected, "{line}");
        }
        eprintln!("Chromium matched 3628 redirect location decisions");
    }
}
