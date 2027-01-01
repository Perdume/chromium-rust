// Blink URLSearchParams::SetInputWithoutUpdate, EncodeAsFormData and
// FormDataEncoder::EncodeStringAsFormData (kDoNotNormalizeCRLF).
use percent_encoding::percent_decode_str;

pub type Pairs = Vec<(String, String)>;

fn decode(raw: &str) -> String {
    percent_decode_str(&raw.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned()
}

pub fn parse(query: &str) -> Pairs {
    query
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|field| {
            let (key, value) = field.split_once('=').unwrap_or((field, ""));
            (decode(key), decode(value))
        })
        .collect()
}

fn encode(out: &mut String, value: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in value.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'-' | b'.' | b'_' | b'*' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                out.push(byte as char)
            }
            _ => {
                out.push('%');
                out.push(HEX[usize::from(byte >> 4)] as char);
                out.push(HEX[usize::from(byte & 15)] as char);
            }
        }
    }
}

pub fn serialize_fields<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let mut out = String::new();
    for (name, value) in pairs {
        if !out.is_empty() {
            out.push('&')
        }
        encode(&mut out, name);
        out.push('=');
        encode(&mut out, value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn serialize(pairs: &[(String, String)]) -> String {
        serialize_fields(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
    }

    #[test]
    fn blink_encoded_form_data() {
        let mut pairs = Pairs::new();
        assert_eq!(serialize(&pairs), "");
        pairs.push(("name".into(), "value".into()));
        assert_eq!(serialize(&pairs), "name=value");
        pairs.push(("another name".into(), "another value".into()));
        assert_eq!(serialize(&pairs), "name=value&another+name=another+value");
    }
    #[test]
    fn invalid_utf8_and_form_delimiters() {
        let data = parse("q=한+글%2B&x=%00%0A%0D&y=%ff%&z=a=b&&=");
        assert_eq!(
            serialize(&data),
            "q=%ED%95%9C+%EA%B8%80%2B&x=%00%0A%0D&y=%EF%BF%BD%25&z=a%3Db&="
        );
        assert_eq!(parse(&serialize(&data)), data);
    }

    #[test]
    #[ignore = "run upstream/compare-form.sh with the verified Chromium sources"]
    fn blink_form_encoding() {
        use std::io::{BufRead, BufReader};
        let file = std::fs::File::open(std::env::var_os("BLINK_FORM_VECTORS").unwrap()).unwrap();
        let mut rows = BufReader::new(file).lines();
        let mut count = 0;
        for start in (0..=0x10ffff).step_by(256) {
            let pairs: Pairs = (start..start + 256)
                .filter_map(char::from_u32)
                .map(|c| (c.to_string(), c.to_string()))
                .collect();
            if pairs.is_empty() {
                continue;
            }
            let expected = rows.next().unwrap().unwrap();
            assert_eq!(serialize(&pairs), expected, "starting at U+{start:04X}");
            assert_eq!(parse(&expected), pairs);
            count += pairs.len();
        }
        assert!(rows.next().is_none());
        assert_eq!(count, 1_112_064);
        eprintln!("Blink form encoding matched {count} scalar values in both keys and values");
    }
}
